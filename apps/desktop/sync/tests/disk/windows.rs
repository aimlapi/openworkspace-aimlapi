//! What only Windows does: a file that a program has open keeps its place there, unless the program says otherwise.

use crate::{Place, life::Synced, read};
use ows_sync::{
    disk::Disk,
    files::{Files, Kind},
    remote::MINE,
    report::{State, Why},
};
use std::{
    fs::{self, File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};

/// Lets others read, and read and write. None may rename or remove it.
const READ: u32 = 1;
const READ_AND_WRITE: u32 = 3;

fn open(path: &Path, share: u32) -> File {
    let mut how = OpenOptions::new();
    how.read(true).share_mode(share).open(path).unwrap()
}
fn names(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).unwrap().flatten();
    let names = names.filter_map(|entry| entry.file_name().into_string().ok());
    let mut names: Vec<String> = names.filter(|name| name != "trash").collect();
    names.sort();
    names
}

/// For every way to open it. After it nothing has another name, and nothing a second one.
fn while_open(name: &str, act: impl Fn(&Disk, &Place) -> std::io::Result<()>) {
    for share in [0, READ, READ_AND_WRITE] {
        let place = Place::new(&format!("{name}-{share}"));
        let disk = Disk::with_trash(place.at("trash"));
        for name in ["a.log", "new"] {
            fs::write(place.at(name), name).unwrap();
        }
        let before = names(&place.0);
        let file = open(&place.at("a.log"), share);
        let answer = act(&disk, &place);
        let now = names(&place.0);
        assert!(answer.is_err(), "shared as {share}, it went: {now:?}");
        assert_eq!(now, before, "shared as {share}: {answer:?}");
        let held = disk.held(&place.at("a.log"));
        assert_eq!(
            held,
            Some(place.at("a.log")),
            "shared as {share}: {answer:?}"
        );
        drop(file);
        assert_eq!(
            disk.held(&place.at("a.log")),
            None,
            "closed, shared as {share}"
        );
        let answer = act(&disk, &place);
        assert!(answer.is_ok(), "closed: {answer:?}");
    }
}

#[test]
fn an_open_file_gets_no_other_name() {
    while_open("renamed", |disk, place| {
        disk.place(&place.at("a.log"), &place.at("b.log"))
    });
}

#[test]
fn an_open_file_is_not_replaced() {
    while_open("replaced", |disk, place| {
        disk.replace(&place.at("new"), &place.at("a.log"), &place.at("old"))
    });
}

#[test]
fn an_open_file_does_not_go_to_the_trash() {
    while_open("trashed", |disk, place| disk.trash(&place.at("a.log")));
}

#[test]
fn a_folder_with_an_open_file_stays() {
    let place = Place::new("folder");
    let disk = Disk::with_trash(place.at("trash"));
    fs::create_dir(place.at("Team")).unwrap();
    fs::write(place.at("Team/b.log"), "b").unwrap();
    for share in [0, READ, READ_AND_WRITE] {
        let file = open(&place.at("Team/b.log"), share);
        let answer = disk.place(&place.at("Team"), &place.at("Crew"));
        let now = names(&place.0);
        assert!(answer.is_err(), "shared as {share}, it went: {now:?}");
        assert_eq!(now, ["Team"], "shared as {share}: {answer:?}");
        let held = disk.held(&place.at("Team"));
        assert_eq!(
            held,
            Some(place.at("Team/b.log")),
            "shared as {share}: {answer:?}"
        );
        drop(file);
    }
    let answer = disk.place(&place.at("Team"), &place.at("Crew"));
    assert!(answer.is_ok(), "closed: {answer:?}");
}

/// Longer than the system takes from those who do not ask for it.
#[test]
fn a_file_goes_to_a_long_path() {
    let place = Place::new("long");
    let disk = Disk::with_trash(place.at("trash"));
    fs::write(place.at("a.log"), "a").unwrap();
    let long = place.at(&["x".repeat(100), "y".repeat(100), "z".repeat(100)].join("/"));
    fs::create_dir_all(&long).unwrap();
    let answer = disk.place(&place.at("a.log"), &long.join("a.log"));
    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(read(&long.join("a.log")), "a");
}

/// A junction leads somewhere else, as a link does.
#[test]
fn a_junction_is_a_link() {
    let place = Place::new("junction");
    let disk = Disk::with_trash(place.at("trash"));
    fs::create_dir(place.at("Team")).unwrap();
    crate::life::link(&place.at("Link"), &place.at("Team"));
    let seen = disk.look(&place.at("Link")).unwrap();
    assert_eq!(seen.kind, Kind::Link, "{seen:?}");
}

/// The system's own Recycle Bin, which refuses what is open.
#[test]
fn what_is_removed_goes_to_the_recycle_bin() {
    let place = Place::new("bin");
    let disk = Disk::default();
    fs::create_dir(place.at("Team")).unwrap();
    for name in ["ows-sync test.txt", "Team/a.txt"] {
        fs::write(place.at(name), "a test of the sync folder").unwrap();
    }
    let file = open(&place.at("Team/a.txt"), 0);
    let answer = disk.trash(&place.at("Team"));
    assert!(answer.is_err(), "a folder with an open file went");
    assert!(place.at("Team/a.txt").exists(), "{answer:?}");
    drop(file);
    for name in ["Team", "ows-sync test.txt"] {
        let answer = disk.trash(&place.at(name));
        assert!(answer.is_ok(), "{name}: {answer:?}");
        assert!(!place.at(name).exists(), "{name} is still there");
    }
}

/// The whole engine: a name given in Drive, and a conflict, while a program has both files open.
#[test]
fn an_open_file_is_told_of_and_multiplies_nothing() {
    let at = Synced::new("waits", &[("a.log", "a"), ("c.log", "c")]);
    let id = |name: &str| {
        let mut items = at.cloud.items().into_iter();
        items.find(|(_, item)| item.name == name).unwrap().0
    };
    let (a, c) = (id("a.log"), id("c.log"));
    at.sync().pause(true);
    at.wait("the pause", || {
        at.sync().shown().status.state == State::Paused
    });
    fs::write(at.mine.join("c.log"), "from the computer").unwrap();
    at.cloud.save(&c, b"from Grace");
    at.cloud.change(&a, |item| item.name = "b.log".into());
    let files = ["a.log", "c.log"].map(|name| open(&at.mine.join(name), READ));
    at.sync().changed_there(None);
    at.sync().pause(false);
    at.wait("both are told of", || {
        let told = at.sync().shown().status.troubles;
        told.len() == 2 && told.iter().all(|told| told.why == Why::InUse)
    });
    for _ in 0..3 {
        at.sync().try_again();
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(names(&at.mine), ["a.log", "c.log"]);
        assert_eq!(at.cloud.items().len(), 2);
    }
    drop(files);
    at.sync().try_again();
    at.wait("the new name", || read(&at.mine.join("b.log")) == "a");
    at.wait("one copy", || {
        names(&at.mine).len() == 3 && at.cloud.items().len() == 3
    });
    at.rests();
    assert_eq!(at.sync().shown().status.troubles, []);
    assert_eq!(read(&at.mine.join("c.log")), "from Grace");
    assert!(at.cloud.items().values().all(|item| item.parent == MINE));
}
