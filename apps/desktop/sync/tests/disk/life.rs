//! What a person does in the synced folder and in Drive while the client is open, and while it is not.

use crate::{Place, begin, drive, read, setting, wait_or_say};
use ows_sync::{
    folder::Unfit,
    remote::MINE,
    report::{Question, State},
    run::Sync,
    testing::{Fuse, cloud::Cloud},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

/// A folder that is in step with a Drive, and at rest.
pub struct Synced {
    sync: Option<Sync>,
    pub cloud: Arc<Cloud>,
    /// Where the folder is.
    pub root: PathBuf,
    pub mine: PathBuf,
    pub place: Place,
}
impl Synced {
    pub fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let place = Place::new(name);
        let cloud = Arc::new(Cloud::new(Arc::new(Fuse::new()), 1));
        cloud.options.lock().unwrap().part = 64 * 1024;
        for (path, bytes) in files {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            let parent = match folder {
                "" => MINE.to_owned(),
                _ => cloud.folder(MINE, folder),
            };
            cloud.file(&parent, name, bytes.as_bytes());
        }
        let root = place.at("Open Workspace");
        let synced = Self {
            sync: Some(begin(&place, &cloud, || {})),
            cloud,
            mine: root.join("My files"),
            root,
            place,
        };
        for (path, bytes) in files {
            synced.wait("a file of Drive", || {
                read(&synced.mine.join(path)) == *bytes
            });
        }
        synced.rests();
        synced
    }
    pub fn sync(&self) -> &Sync {
        self.sync.as_ref().expect("it is open")
    }
    /// Waits, and says in the end what the engine shows, what is on the disk and what is in Drive.
    #[track_caller]
    pub fn wait(&self, what: &str, until: impl FnMut() -> bool) {
        wait_or_say(what, until, || {
            let shown = self.sync.as_ref().map(Sync::shown);
            let mut here = vec![];
            let mut waiting = vec![self.place.0.clone()];
            while let Some(folder) = waiting.pop() {
                for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                    here.push(entry.path());
                    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        waiting.push(entry.path());
                    }
                }
            }
            here.sort();
            let there = self.cloud.items().into_values();
            let there: Vec<_> = there.map(|item| (item.name, item.trashed)).collect();
            format!("The engine: {shown:#?}\nThe disk: {here:#?}\nDrive: {there:?}")
        });
    }
    #[track_caller]
    pub fn rests(&self) {
        self.wait("rest", || self.sync().shown().status.state == State::Even);
    }
    #[track_caller]
    pub fn asks(&self, question: &Question) {
        self.wait("the question", || {
            self.sync().shown().status.state == State::Asking(question.clone())
        });
    }
    fn is_in_drive(&self, name: &str, bytes: &str) -> bool {
        drive(&self.cloud, name).as_deref() == Some(bytes)
    }
}

#[test]
fn what_is_written_here_goes_to_drive() {
    let at = Synced::new("written", &[("Plan.txt", "from Drive")]);
    fs::write(at.mine.join("Plan.txt"), "from the computer").unwrap();
    fs::create_dir(at.mine.join("Team")).unwrap();
    fs::write(at.mine.join("Team/a.txt"), "a").unwrap();
    at.wait("the changed file", || {
        at.is_in_drive("Plan.txt", "from the computer")
    });
    at.wait("the new file", || at.is_in_drive("a.txt", "a"));
    assert_eq!(at.cloud.items().len(), 3);
}

#[test]
fn another_way_to_write_a_name_goes_both_ways() {
    let at = Synced::new("letters", &[("Team/a.txt", "a"), ("Plan.txt", "plan")]);
    fs::rename(at.mine.join("Team"), at.mine.join("team")).unwrap();
    at.wait("the name in Drive", || {
        at.cloud.items().values().any(|item| item.name == "team")
    });
    let items = at.cloud.items();
    let (plan, _) = items
        .iter()
        .find(|(_, item)| item.name == "Plan.txt")
        .unwrap();
    at.cloud.change(plan, |item| item.name = "PLAN.txt".into());
    at.sync().changed_there(Some(plan));
    at.wait("the name here", || {
        let names = fs::read_dir(&at.mine).unwrap().flatten();
        names
            .into_iter()
            .any(|entry| entry.file_name() == "PLAN.txt")
    });
    at.rests();
    assert_eq!(at.sync().shown().status.troubles, []);
    assert_eq!(at.cloud.items().len(), 3);
}

#[test]
fn what_happens_in_drive_comes_here() {
    let at = Synced::new("comes", &[("Plan.txt", "from Drive")]);
    let items = at.cloud.items();
    let (plan, _) = items
        .iter()
        .find(|(_, item)| item.name == "Plan.txt")
        .unwrap();
    at.cloud.save(plan, b"by Grace");
    at.sync().changed_there(Some(plan));
    at.wait("a change in Drive", || {
        read(&at.mine.join("Plan.txt")) == "by Grace"
    });
    let large = "0123456789".repeat(300_000);
    let id = at.cloud.file(MINE, "Large.txt", large.as_bytes());
    at.sync().changed_there(Some(&id));
    at.wait("a large file", || read(&at.mine.join("Large.txt")) == large);
    at.cloud.change(plan, |item| item.trashed = true);
    at.sync().changed_there(Some(plan));
    at.wait("a removal in Drive", || !at.mine.join("Plan.txt").exists());
    assert_eq!(fs::read_dir(at.place.at("trash")).unwrap().count(), 1);
    at.rests();
    assert_eq!(at.sync().shown().status.troubles, []);
}

#[test]
fn another_client_does_not_open_the_same_folder() {
    let at = Synced::new("another", &[]);
    let another = setting(&at.place, &at.cloud).open(|| {});
    assert!(matches!(another, Err(Unfit::Store(_))));
}

#[test]
fn what_happened_while_it_was_closed_is_found() {
    let mut at = Synced::new("closed", &[("Team/a.txt", "a"), ("Large.txt", "large")]);
    drop(at.sync.take());
    fs::write(at.mine.join("Team/a.txt"), "while it was closed").unwrap();
    fs::rename(at.mine.join("Large.txt"), at.mine.join("Team/Larger.txt")).unwrap();
    at.sync = setting(&at.place, &at.cloud).open(|| {}).unwrap();
    at.wait("what happened meanwhile", || {
        at.is_in_drive("a.txt", "while it was closed") && at.is_in_drive("Larger.txt", "large")
    });
    assert_eq!(at.cloud.items().len(), 3);
}

#[test]
fn paused_nothing_moves() {
    let at = Synced::new("paused", &[("a.txt", "a")]);
    at.sync().pause(true);
    fs::write(at.mine.join("a.txt"), "paused").unwrap();
    at.wait("the pause", || {
        at.sync().shown().status.state == State::Paused
    });
    std::thread::sleep(Duration::from_secs(3));
    assert!(at.is_in_drive("a.txt", "a"));
    at.sync().pause(false);
    at.wait("the rest", || at.is_in_drive("a.txt", "paused"));
}

/// The person moves the whole folder and says where it is.
#[test]
fn a_folder_that_was_moved_is_asked_for() {
    let mut at = Synced::new("moved", &[("Team/a.txt", "a")]);
    let moved = at.place.at("Moved");
    fs::rename(&at.root, &moved).unwrap();
    at.asks(&Question::FolderGone);
    assert!(!at.sync().moved_to(&at.place.at("trash")).recv().unwrap());
    assert!(at.sync().moved_to(&moved).recv().unwrap());
    fs::write(moved.join("My files/Team/a.txt"), "moved").unwrap();
    at.wait("the moved folder", || at.is_in_drive("a.txt", "moved"));
    at.rests();
    let sync = at.sync.take().unwrap();
    assert_eq!(sync.stop(), []);
    assert_eq!(read(&moved.join("My files/Team/a.txt")), "moved");
    assert!(!moved.join(".open-workspace").exists());
}

#[cfg(unix)]
pub fn link(at: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}
/// A junction, which anybody may make. People move a folder to another disk with these.
#[cfg(windows)]
pub fn link(at: &Path, to: &Path) {
    // It takes what follows a `/` for something else than a name.
    let [at, to] = [at, to].map(|path| path.components().collect::<PathBuf>());
    let mut asked = std::process::Command::new("cmd");
    let answer = asked.args(["/C", "mklink", "/J"]).arg(at).arg(to).output();
    let answer = answer.unwrap();
    assert!(answer.status.success(), "{answer:?}");
}

/// The person moves the whole folder to another place, or to another disk, and leaves a link.
#[test]
fn a_link_in_the_place_of_the_folder_is_asked_about() {
    let at = Synced::new("link", &[("Team/a.txt", "a")]);
    let moved = at.place.at("Moved");
    fs::rename(&at.root, &moved).unwrap();
    link(&at.root, &moved);
    at.asks(&Question::FolderGone);
    assert!(!at.sync().moved_to(&at.root).recv().unwrap());
    assert!(at.sync().moved_to(&moved).recv().unwrap());
    at.rests();
    let team = moved.join("My files/Team");
    let away = at.place.at("Team");
    fs::rename(&team, &away).unwrap();
    link(&team, &away);
    at.asks(&Question::LinkHere {
        path: "My files/Team".into(),
        files: 1,
    });
    assert!(at.cloud.items().values().all(|item| !item.trashed));
}
