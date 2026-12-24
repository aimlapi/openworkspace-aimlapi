//! A file system in memory: numbers that are given again, names compared as the system does, and a power cut that
//! takes back what was not on the disk yet.

use super::Fuse;
use crate::{
    files::{Files, Identity, Kind, Seen, Sink, Source},
    names::{self, System},
    tree::{on_disk, within},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    io::{self, Cursor, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

#[derive(Clone)]
struct Node {
    kind: Kind,
    bytes: Arc<Vec<u8>>,
    /// How much of the bytes a power cut leaves.
    kept: usize,
    modified: i64,
    changed: i64,
    born: i64,
    read_only: bool,
    names: BTreeMap<String, u64>,
    /// The second, short names Windows gives those with long ones. They find a file, and nothing shows them.
    short: BTreeMap<String, String>,
}

#[derive(Clone)]
struct World {
    nodes: BTreeMap<u64, Node>,
    free: Vec<u64>,
    next: u64,
    clock: i64,
    /// Files that a program has open and that keep their names until it closes them, as on Windows.
    open: BTreeSet<u64>,
}

const ROOT: u64 = 1;

pub struct Memory {
    system: System,
    pub fuse: Arc<Fuse>,
    world: Mutex<World>,
    /// The world before every change of a name that is not on the disk yet.
    before: Mutex<Vec<World>>,
    pub options: Mutex<Options>,
}

/// How the disk behaves.
#[derive(Clone, Debug)]
pub struct Options {
    /// Two files can exchange their names in one step.
    pub exchanges: bool,
    /// A file says when it was made.
    pub born: bool,
    /// Bytes that fit on the disk.
    pub room: Option<u64>,
    /// Paths nobody may read or write, by a part of them.
    pub denied: Vec<String>,
}

type Done<T = ()> = io::Result<T>;

impl Memory {
    pub fn new(system: System, fuse: Arc<Fuse>) -> Self {
        let mut world = World {
            nodes: BTreeMap::new(),
            free: vec![],
            next: ROOT,
            clock: 1_000,
            open: BTreeSet::new(),
        };
        world.make(Kind::Folder);
        Self {
            system,
            fuse,
            world: Mutex::new(world),
            before: Mutex::default(),
            options: Mutex::new(Options {
                exchanges: true,
                born: true,
                room: None,
                denied: vec![],
            }),
        }
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn options(&self) -> MutexGuard<'_, Options> {
        self.options.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn allowed(&self, path: &Path) -> Done {
        let path = path.to_string_lossy();
        if self.options().denied.iter().any(|part| path.contains(part)) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    /// A step of the engine that changes a name.
    fn change<T>(&self, act: impl FnOnce(&mut World) -> Done<T>) -> Done<T> {
        self.fuse.step()?;
        let mut world = self.world();
        self.before
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(world.clone());
        world.clock += 1;
        act(&mut world)
    }

    fn seen(&self, number: u64, node: &Node) -> Seen {
        Seen {
            kind: node.kind,
            size: node.bytes.len() as u64,
            modified: node.modified,
            changed: node.changed,
            identity: Some(Identity {
                number: (number, 0),
                born: if self.options().born { node.born } else { 0 },
            }),
            read_only: node.read_only,
        }
    }

    // What the person does. It is on the disk at once and burns nothing.

    fn person<T>(&self, act: impl FnOnce(&mut World) -> Done<T>) -> Done<T> {
        let mut world = self.world();
        world.clock += 1;
        let answer = act(&mut world);
        for node in world.nodes.values_mut() {
            node.kept = node.bytes.len();
        }
        self.before
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        answer
    }
    /// Writes into the file that is there, or makes one.
    pub fn save(&self, path: &Path, bytes: &[u8]) -> Done {
        self.person(|world| {
            let number = match world.find(self.system, path) {
                Ok(number) => number,
                Err(_) => world.add(self.system, path, Kind::File)?,
            };
            world.put(number, bytes)
        })
    }
    /// Saves as careful programs do: a new file, renamed over the old one.
    pub fn save_anew(&self, path: &Path, bytes: &[u8]) -> Done {
        self.person(|world| {
            let _ = world.remove(self.system, path);
            let number = world.add(self.system, path, Kind::File)?;
            world.put(number, bytes)
        })
    }
    pub fn folder(&self, path: &Path) -> Done {
        self.person(|world| world.add(self.system, path, Kind::Folder).map(drop))
    }
    pub fn special(&self, path: &Path, kind: Kind) -> Done {
        self.person(|world| world.add(self.system, path, kind).map(drop))
    }
    pub fn rename(&self, from: &Path, to: &Path) -> Done {
        self.person(|world| world.rename(self.system, from, to))
    }
    pub fn delete(&self, path: &Path) -> Done {
        self.person(|world| world.remove(self.system, path))
    }
    /// A program opens a file and lets nobody rename or remove it.
    pub fn open(&self, path: &Path) -> Done {
        self.person(|world| {
            let number = world.find(self.system, path)?;
            world.open.insert(number);
            Ok(())
        })
    }
    /// All programs close what they have open.
    pub fn close(&self) -> Done {
        self.person(|world| {
            world.open.clear();
            Ok(())
        })
    }
    pub fn bytes(&self, path: &Path) -> Option<Vec<u8>> {
        let world = self.world();
        let number = world.find(self.system, path).ok()?;
        let node = &world.nodes[&number];
        (node.kind == Kind::File).then(|| node.bytes.to_vec())
    }
    /// Every path below `folder`, with the bytes of files.
    pub fn all(&self, folder: &Path) -> Vec<(String, Option<Vec<u8>>)> {
        let world = self.world();
        let mut all = vec![];
        let Ok(number) = world.find(self.system, folder) else {
            return all;
        };
        let mut waiting = vec![(String::new(), number)];
        while let Some((path, number)) = waiting.pop() {
            for (name, number) in &world.nodes[&number].names {
                let node = &world.nodes[number];
                let path = within(&path, name);
                let bytes = (node.kind == Kind::File).then(|| node.bytes.to_vec());
                all.push((path.clone(), bytes));
                waiting.push((path, *number));
            }
        }
        all.sort();
        all
    }

    /// The power went. Of what the engine did since everything was on the disk, some is there and some is not.
    pub fn power_cut(&self, random: &mut fastrand::Rng) {
        let mut before = self.before.lock().unwrap_or_else(PoisonError::into_inner);
        let mut world = self.world();
        let at = random.usize(0..=before.len());
        if at < before.len() {
            // Bytes that are on the disk stay there, also where the name they got last is not.
            let now = std::mem::replace(&mut *world, before[at].clone());
            for (number, node) in &mut world.nodes {
                if let Some(now) = now.nodes.get(number).filter(|now| now.born == node.born) {
                    (node.kept, node.bytes) = (now.kept, now.bytes.clone());
                }
            }
        }
        before.clear();
        world.open.clear();
        for node in world.nodes.values_mut() {
            if node.kept < node.bytes.len() {
                let left = random.usize(node.kept..=node.bytes.len());
                node.bytes = Arc::new(node.bytes[..left].to_vec());
                node.kept = left;
            }
        }
    }
}

/// The `number`th short name for a long one, as Windows makes them. None for a name that is short itself.
fn short(name: &str, number: usize) -> Option<String> {
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let short = |text: &str, most| -> String {
        let letters = text.chars().filter(|letter| !matches!(letter, ' ' | '.'));
        letters.take(most).collect()
    };
    if short(stem, 8) == stem && short(ending, 3) == ending {
        return None;
    }
    let name = format!("{}~{number}.{}", short(stem, 6), short(ending, 3));
    Some(name.trim_end_matches('.').to_uppercase())
}

impl World {
    fn make(&mut self, kind: Kind) -> u64 {
        let number = self.free.pop().unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        });
        let node = Node {
            kind,
            bytes: Arc::default(),
            kept: 0,
            modified: self.clock,
            changed: self.clock,
            born: self.clock,
            read_only: false,
            names: BTreeMap::new(),
            short: BTreeMap::new(),
        };
        self.nodes.insert(number, node);
        number
    }
    fn find(&self, system: System, path: &Path) -> Done<u64> {
        let mut at = ROOT;
        for part in path.components() {
            let Component::Normal(name) = part else {
                continue;
            };
            let node = &self.nodes[&at];
            if node.kind != Kind::Folder {
                return Err(io::ErrorKind::NotADirectory.into());
            }
            let name = names::key(&name.to_string_lossy(), system);
            let is = |other: &str| names::key(other, system) == name;
            let is_short = |other: &String| node.short.get(other).is_some_and(|short| is(short));
            let found = node
                .names
                .iter()
                .find(|(other, _)| is(other) || is_short(other));
            at = *found.ok_or(io::ErrorKind::NotFound)?.1;
        }
        Ok(at)
    }
    fn split(&self, system: System, path: &Path) -> Done<(u64, String)> {
        let folder = self.find(system, path.parent().unwrap_or(Path::new("/")))?;
        if self.nodes[&folder].kind != Kind::Folder {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        Ok((folder, name.to_string_lossy().into_owned()))
    }
    fn add(&mut self, system: System, path: &Path, kind: Kind) -> Done<u64> {
        let (folder, name) = self.split(system, path)?;
        if self.find(system, path).is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if name.encode_utf16().count() > 255 {
            return Err(io::ErrorKind::InvalidFilename.into());
        }
        let number = self.make(kind);
        self.insert(system, folder, name, number);
        Ok(number)
    }
    /// A short name is given once, and never one that something there has already.
    fn insert(&mut self, system: System, folder: u64, name: String, number: u64) {
        let node = self.folder(folder);
        node.short.retain(|long, _| node.names.contains_key(long));
        node.short.remove(&name);
        if system == System::Windows {
            let is_taken = |short: &String| {
                let mut all = node.names.keys().chain(node.short.values());
                all.any(|other| names::key(other, system) == names::key(short, system))
            };
            let mut all = (1..).map_while(|at| short(&name, at));
            if let Some(short) = all.find(|short| !is_taken(short)) {
                node.short.insert(name.clone(), short);
            }
        }
        node.names.insert(name, number);
    }
    fn folder(&mut self, number: u64) -> &mut Node {
        let clock = self.clock;
        let node = self.nodes.get_mut(&number).expect("the folder is there");
        (node.modified, node.changed) = (clock, clock);
        node
    }
    fn put(&mut self, number: u64, bytes: &[u8]) -> Done {
        let clock = self.clock;
        let node = self.nodes.get_mut(&number).expect("the file is there");
        if node.kind != Kind::File {
            return Err(io::ErrorKind::IsADirectory.into());
        }
        if node.read_only {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        node.bytes = Arc::new(bytes.to_vec());
        (node.modified, node.changed) = (clock, clock);
        Ok(())
    }
    /// Fails where something is at `to`, unless it is the same entry under another writing of its name.
    fn rename(&mut self, system: System, from: &Path, to: &Path) -> Done {
        let number = self.find(system, from)?;
        if self.find(system, to).is_ok_and(|there| there != number) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let ((old, old_name), (new, name)) = (self.split(system, from)?, self.split(system, to)?);
        // Not into itself.
        let mut waiting = vec![number];
        while let Some(at) = waiting.pop() {
            if at == new {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            waiting.extend(self.nodes[&at].names.values());
        }
        let key = names::key(&old_name, system);
        self.folder(old)
            .names
            .retain(|name, _| names::key(name, system) != key);
        self.insert(system, new, name, number);
        let clock = self.clock;
        self.nodes.get_mut(&number).expect("it is there").changed = clock;
        Ok(())
    }
    /// The open file that `path` is, or that is in the folder it is.
    fn held(&self, system: System, path: &Path) -> Option<PathBuf> {
        let mut waiting = vec![(path.to_owned(), self.find(system, path).ok()?)];
        while let Some((path, number)) = waiting.pop() {
            if self.open.contains(&number) {
                return Some(path);
            }
            let names = self.nodes[&number].names.iter();
            waiting.extend(names.map(|(name, number)| (on_disk(&path, name), *number)));
        }
        None
    }
    /// How Windows refuses to let a file go, and a folder with an open file in it.
    fn is_free(&self, system: System, path: &Path) -> Done {
        match self.held(system, path) {
            Some(held) if held == path => Err(io::ErrorKind::ResourceBusy.into()),
            Some(_) => Err(io::ErrorKind::PermissionDenied.into()),
            None => Ok(()),
        }
    }
    fn remove(&mut self, system: System, path: &Path) -> Done {
        let number = self.find(system, path)?;
        let (folder, name) = self.split(system, path)?;
        let key = names::key(&name, system);
        self.folder(folder)
            .names
            .retain(|name, _| names::key(name, system) != key);
        let mut waiting = vec![number];
        while let Some(at) = waiting.pop() {
            waiting.extend(self.nodes[&at].names.values());
            self.nodes.remove(&at);
            self.open.remove(&at);
            // The next file gets the number, as on many disks.
            self.free.push(at);
        }
        Ok(())
    }
}

/// Where the trash of this system is.
pub fn trash() -> PathBuf {
    PathBuf::from("/trash")
}

struct Pen {
    memory: Arc<Memory>,
    number: u64,
}
impl Write for Pen {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let alive = self.memory.fuse.burn();
        let room = self.memory.options().room;
        let mut world = self.memory.world();
        let used: usize = world.nodes.values().map(|node| node.bytes.len()).sum();
        let clock = world.clock;
        let Some(node) = world.nodes.get_mut(&self.number) else {
            return Err(io::ErrorKind::NotFound.into());
        };
        // A crash in the middle of writing leaves a part of it.
        let much = if alive { bytes.len() } else { bytes.len() / 2 };
        if room.is_some_and(|room| (used + much) as u64 > room) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let mut all = node.bytes.to_vec();
        all.extend(&bytes[..much]);
        node.bytes = Arc::new(all);
        (node.modified, node.changed) = (clock, clock);
        if alive {
            Ok(much)
        } else {
            Err(io::Error::other("the fuse has blown"))
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Sink for Pen {
    fn keep(&mut self) -> io::Result<()> {
        self.memory.fuse.step()?;
        let mut world = self.memory.world();
        if let Some(node) = world.nodes.get_mut(&self.number) {
            node.kept = node.bytes.len();
        }
        Ok(())
    }
}

/// `Files` of a memory that a pen can hold on to.
pub struct Shared(pub Arc<Memory>);

impl Files for Shared {
    fn system(&self) -> System {
        self.0.system
    }
    fn look(&self, path: &Path) -> io::Result<Seen> {
        self.0.fuse.alive()?;
        let world = self.0.world();
        let number = world.find(self.0.system, path)?;
        Ok(self.0.seen(number, &world.nodes[&number]))
    }
    fn list(&self, folder: &Path) -> io::Result<Vec<(OsString, Seen)>> {
        self.0.fuse.alive()?;
        self.0.allowed(folder)?;
        let world = self.0.world();
        let number = world.find(self.0.system, folder)?;
        let names = world.nodes[&number].names.iter();
        Ok(names
            .map(|(name, number)| (name.into(), self.0.seen(*number, &world.nodes[number])))
            .collect())
    }
    fn read(&self, path: &Path) -> io::Result<Box<dyn Source>> {
        self.0.fuse.alive()?;
        self.0.allowed(path)?;
        let bytes = self.0.bytes(path).ok_or(io::ErrorKind::NotFound)?;
        Ok(Box::new(Cursor::new(bytes)))
    }
    fn write(&self, path: &Path, go_on: bool) -> io::Result<Box<dyn Sink>> {
        self.0.allowed(path)?;
        let number = if go_on {
            self.0.world().find(self.0.system, path)?
        } else {
            self.0
                .change(|world| world.add(self.0.system, path, Kind::File))?
        };
        Ok(Box::new(Pen {
            memory: self.0.clone(),
            number,
        }))
    }
    fn dress(
        &self,
        path: &Path,
        modified_ms: i64,
        read_only: bool,
        _like: Option<&Path>,
    ) -> io::Result<()> {
        self.0.fuse.step()?;
        let mut world = self.0.world();
        let number = world.find(self.0.system, path)?;
        let clock = world.clock;
        let node = world.nodes.get_mut(&number).expect("it is there");
        node.modified = modified_ms * 1_000_000;
        (node.changed, node.read_only) = (clock, read_only);
        Ok(())
    }
    fn set_read_only(&self, path: &Path, read_only: bool) -> io::Result<()> {
        self.0.allowed(path)?;
        self.0.change(|world| {
            let number = world.find(self.0.system, path)?;
            let clock = world.clock;
            let node = world.nodes.get_mut(&number).expect("it is there");
            if node.read_only != read_only {
                (node.changed, node.read_only) = (clock, read_only);
            }
            Ok(())
        })
    }
    fn make_folder(&self, path: &Path) -> io::Result<()> {
        self.0.allowed(path)?;
        self.0
            .change(|world| world.add(self.0.system, path, Kind::Folder).map(drop))
    }
    fn place(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.0.allowed(from)?;
        self.0.allowed(to)?;
        self.0.change(|world| {
            world.is_free(self.0.system, from)?;
            world.rename(self.0.system, from, to)
        })
    }
    fn replace(&self, new: &Path, target: &Path, old: &Path) -> io::Result<()> {
        self.0.allowed(target)?;
        if !self.0.options().exchanges {
            self.place(target, old)?;
            return self.place(new, target).inspect_err(|_| {
                let _ = self.place(old, target);
            });
        }
        let system = self.0.system;
        self.0.change(|world| {
            let middle = new.with_extension("exchange");
            world.find(system, target)?;
            world.is_free(system, target)?;
            world.rename(system, new, &middle)?;
            world.rename(system, target, new)?;
            world.rename(system, &middle, target)
        })?;
        self.place(new, old)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.0.change(|world| {
            world.is_free(self.0.system, path)?;
            world.remove(self.0.system, path)
        })
    }
    fn remove_empty_folder(&self, path: &Path) -> io::Result<()> {
        self.0.change(|world| {
            let number = world.find(self.0.system, path)?;
            if !world.nodes[&number].names.is_empty() {
                return Err(io::ErrorKind::DirectoryNotEmpty.into());
            }
            world.remove(self.0.system, path)
        })
    }
    fn trash(&self, path: &Path) -> io::Result<()> {
        self.0.allowed(path)?;
        self.0.change(|world| {
            world.is_free(self.0.system, path)?;
            if world.find(self.0.system, &trash()).is_err() {
                world.add(self.0.system, &trash(), Kind::Folder)?;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let number = world.clock;
            world.rename(
                self.0.system,
                path,
                &trash().join(format!("{number} {name}")),
            )
        })
    }
    fn keep_names(&self, folder: &Path) -> io::Result<()> {
        self.0.fuse.step()?;
        self.0.world().find(self.0.system, folder)?;
        self.0
            .before
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        Ok(())
    }
    fn room(&self, _: &Path) -> Option<u64> {
        None
    }
    fn held(&self, path: &Path) -> Option<PathBuf> {
        self.0.world().held(self.0.system, path)
    }
}
