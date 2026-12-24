//! The engine on a real disk, with its threads and with what the system says about changes. Drive is in memory.

mod facts;
mod life;
#[cfg(windows)]
mod windows;

use ows_sync::{
    disk::Disk,
    folder::Unfit,
    remote::MINE,
    report::State,
    run::{Setting, Sync},
    testing::{Fuse, cloud::Cloud, desk::words},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

/// A folder of the test's own, gone when it ends.
struct Place(PathBuf);
impl Place {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ows-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn at(&self, inner: &str) -> PathBuf {
        self.0.join(inner)
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn setting(place: &Place, cloud: &Arc<Cloud>) -> Setting {
    Setting {
        files: Arc::new(Disk::with_trash(place.at("trash"))),
        remote: cloud.clone(),
        data: place.at("data"),
        words: words(),
    }
}
fn begin(place: &Place, cloud: &Arc<Cloud>, changed: impl Fn() + Send + 'static) -> Sync {
    let folder = place.at("Open Workspace");
    let mine = [MINE.to_owned()];
    setting(place, cloud)
        .begin(&folder, &mine, false, changed)
        .unwrap()
}

#[track_caller]
fn wait(what: &str, until: impl FnMut() -> bool) {
    wait_or_say(what, until, String::new);
}
/// `instead` is what there was in the end, for whoever cannot be at that computer.
#[track_caller]
fn wait_or_say(what: &str, mut until: impl FnMut() -> bool, instead: impl Fn() -> String) {
    let start = Instant::now();
    while !until() {
        if start.elapsed() > Duration::from_secs(40) {
            panic!("it never came: {what}. {}", instead());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}
fn drive(cloud: &Cloud, name: &str) -> Option<String> {
    let items = cloud.items();
    let (id, _) = items
        .iter()
        .find(|(_, item)| item.name == name && !item.trashed)?;
    Some(String::from_utf8(cloud.bytes(id)?).unwrap())
}

#[test]
fn at_rest_it_does_nothing() {
    let place = Place::new("rest");
    let fuse = Arc::new(Fuse::new());
    let cloud = Arc::new(Cloud::new(fuse.clone(), 1));
    for number in 0..50 {
        cloud.file(MINE, &format!("{number}.txt"), b"some");
    }
    let changed = Arc::new(AtomicUsize::new(0));
    let count = changed.clone();
    let sync = begin(&place, &cloud, move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    wait("the files", || {
        let status = sync.shown().status;
        status.state == State::Even && status.files == 50
    });
    std::thread::sleep(Duration::from_secs(4));
    let (calls, shown) = (fuse.burnt(), changed.load(Ordering::SeqCst));
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(fuse.burnt(), calls);
    assert_eq!(changed.load(Ordering::SeqCst), shown);
}

#[test]
fn after_a_fault_of_its_own_it_waits_to_be_told_to_go_on() {
    let place = Place::new("fault");
    let fuse = Arc::new(Fuse::new());
    let cloud = Arc::new(Cloud::new(fuse.clone(), 1));
    cloud.file(MINE, "a.txt", b"a");
    let faults = Arc::new(AtomicUsize::new(0));
    let fault = |wanted: &'static str| {
        let faults = faults.clone();
        *fuse.meanwhile.lock().unwrap() = Some(Box::new(move |step| {
            if step == wanted {
                faults.fetch_add(1, Ordering::SeqCst);
                panic!("the fault in {step} that the test wants");
            }
        }));
    };
    let broken = |sync: &Sync, times| {
        wait("the fault", || {
            faults.load(Ordering::SeqCst) == times && sync.shown().status.state == State::Broken
        });
    };
    // In a thread that carries bytes, and then in the engine's own.
    fault("fetch");
    let sync = begin(&place, &cloud, || {});
    let mine = place.at("Open Workspace/My files");
    broken(&sync, 1);
    assert!(!mine.join("a.txt").exists());
    fault("list");
    sync.try_again();
    broken(&sync, 2);
    sync.try_again();
    wait("the file", || read(&mine.join("a.txt")) == "a");
    wait("rest", || sync.shown().status.state == State::Even);
    assert_eq!(sync.stop(), []);
}

/// Lets a step of a transfer hang, as after the computer slept: nothing comes, and no error either. It hangs until
/// what this answers says otherwise.
fn hanging(cloud: &Cloud, wanted: &'static str) -> (Arc<AtomicUsize>, Arc<AtomicBool>) {
    let (hangs, over) = (
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let (count, until) = (hangs.clone(), over.clone());
    let mut steps = 0;
    *cloud.fuse.meanwhile.lock().unwrap() = Some(Box::new(move |step| {
        steps += usize::from(step == wanted);
        if steps == 4 {
            count.fetch_add(1, Ordering::SeqCst);
            while !until.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            count.fetch_sub(1, Ordering::SeqCst);
        }
    }));
    (hangs, over)
}

#[test]
fn nobody_waits_for_a_transfer_that_hangs() {
    let place = Place::new("hangs");
    let fuse = Arc::new(Fuse::new());
    let cloud = Arc::new(Cloud::new(fuse.clone(), 1));
    let bytes = "0123456789".repeat(10);
    cloud.file(MINE, "Large.txt", bytes.as_bytes());
    let mine = place.at("Open Workspace/My files");
    let hold = place.at("Open Workspace/.open-workspace");
    let quickly = |what: &str, act: &mut dyn FnMut()| {
        let start = Instant::now();
        act();
        assert!(start.elapsed() < Duration::from_secs(10), "{what} waits");
    };

    // The client ends in the middle of a file that comes, and another one goes on with it.
    let (hangs, over) = hanging(&cloud, "part");
    let mut sync = Some(begin(&place, &cloud, || {}));
    wait("a transfer that hangs", || {
        hangs.load(Ordering::SeqCst) == 1
    });
    quickly("the end of the client", &mut || drop(sync.take()));
    let kept = |hold: &Path| {
        let names = fs::read_dir(hold).unwrap().filter_map(Result::ok);
        let mut kept = names.filter(|entry| entry.file_name() != "folder");
        kept.next().map(|entry| read(&entry.path()))
    };
    assert_eq!(kept(&hold).as_deref(), Some(&bytes[..12]));
    // The one that hung hears again, and changes nothing any more.
    *fuse.meanwhile.lock().unwrap() = None;
    over.store(true, Ordering::SeqCst);
    wait("what hung", || hangs.load(Ordering::SeqCst) == 0);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(kept(&hold).as_deref(), Some(&bytes[..12]));
    let sync = setting(&place, &cloud).open(|| {}).unwrap().unwrap();
    wait("the file", || read(&mine.join("Large.txt")) == bytes);
    wait("rest", || sync.shown().status.state == State::Even);

    // The person ends it for good in the middle of an upload.
    let (hangs, over) = hanging(&cloud, "send");
    fs::write(mine.join("New.txt"), &bytes).unwrap();
    wait("an upload that hangs", || hangs.load(Ordering::SeqCst) == 1);
    let mut sync = Some(sync);
    quickly("the end of syncing", &mut || {
        drop(sync.take().map(Sync::stop));
    });
    assert!(!hold.exists());
    assert_eq!(read(&mine.join("New.txt")), bytes);
    over.store(true, Ordering::SeqCst);
    wait("what hung", || hangs.load(Ordering::SeqCst) == 0);
}

#[test]
fn a_file_that_is_renamed_on_its_way_sets_out_once() {
    let at = life::Synced::new("renamed", &[]);
    at.cloud.options.lock().unwrap().part = 4;
    let (hangs, over) = hanging(&at.cloud, "send");
    fs::write(at.mine.join("Draft.txt"), "0123456789".repeat(10)).unwrap();
    at.wait("an upload", || hangs.load(Ordering::SeqCst) == 1);
    fs::rename(at.mine.join("Draft.txt"), at.mine.join("Plan.txt")).unwrap();
    // Long enough for the engine to look at the new name while the upload goes on under the old one.
    std::thread::sleep(Duration::from_secs(5));
    over.store(true, Ordering::SeqCst);
    at.wait("the new name in Drive", || {
        let items = at.cloud.items();
        items.values().any(|item| item.name == "Plan.txt")
    });
    at.rests();
    assert_eq!(at.cloud.items().len(), 1);
}

#[test]
fn some_folders_do_not_become_the_synced_one() {
    let place = Place::new("unfit");
    let cloud = Arc::new(Cloud::new(Arc::new(Fuse::new()), 1));
    let found = |folder: &Path| setting(&place, &cloud).begin(folder, &[], false, || {});
    fs::create_dir(place.at("full")).unwrap();
    fs::write(place.at("full/a.txt"), "a").unwrap();
    assert!(matches!(found(&place.at("full")), Err(Unfit::NotEmpty)));
    fs::create_dir(place.at("Dropbox")).unwrap();
    let inside = found(&place.at("Dropbox/Open Workspace"));
    assert!(matches!(inside, Err(Unfit::InCloud("Dropbox"))));
    let nowhere = found(&place.at("nowhere/Open Workspace"));
    assert!(matches!(nowhere, Err(Unfit::Here(_))));
    let _sync = found(&place.at("new")).unwrap();
    let inside = found(&place.at("new/folder"));
    assert!(matches!(
        inside,
        Err(Unfit::InCloud("Open Workspace") | Unfit::Store(_))
    ));
}
