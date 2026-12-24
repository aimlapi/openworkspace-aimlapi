//! Files that a program has open and that keep their names until it closes them. What cannot be done now waits, is
//! told of once, and leaves nothing behind however often it is tried.

use crate::{drive, even, even_but_for, happened, with};
use ows_sync::{
    known::What,
    report::{State, Why},
    testing::desk::Desk,
};

fn open(desk: &Desk, path: &str) {
    desk.memory.open(&desk.path(path)).unwrap();
}
/// The program closes everything, which no system tells anyone.
fn close(desk: &mut Desk) {
    desk.memory.close().unwrap();
    even(desk);
}

#[test]
fn an_open_file_gets_its_new_name_once_it_is_closed() {
    let mut desk = with(&[("a.log", "a"), ("Team/b.log", "b")]);
    let (a, team) = (desk.there("a.log").unwrap(), desk.there("Team").unwrap());
    open(&desk, "My files/a.log");
    open(&desk, "My files/Team/b.log");
    desk.cloud.change(&a, |item| item.name = "c.log".into());
    desk.cloud.change(&team, |item| item.name = "Crew".into());
    let before = desk.here();
    for _ in 0..3 {
        // An hour each, with everything that is tried in it.
        even_but_for(
            &mut desk,
            &[
                ("My files/Team/b.log", Why::InUse),
                ("My files/a.log", Why::InUse),
            ],
        );
        assert_eq!(desk.here(), before);
        assert_eq!(desk.cloud.items().len(), 3);
    }
    close(&mut desk);
    assert_eq!(
        desk.here(),
        [
            "My files/",
            "My files/Crew/",
            "My files/Crew/b.log=b",
            "My files/c.log=a"
        ]
    );
    assert_eq!(desk.cloud.items().len(), 3);
    assert_eq!(happened(&mut desk), []);
}

#[test]
fn a_conflict_about_an_open_file_makes_one_copy() {
    let mut desk = with(&[("a.log", "a")]);
    let id = desk.there("a.log").unwrap();
    open(&desk, "My files/a.log");
    desk.save("My files/a.log", "from the computer");
    desk.cloud.save(&id, b"from Grace");
    for _ in 0..3 {
        even_but_for(&mut desk, &[("My files/a.log", Why::InUse)]);
        assert_eq!(desk.here().len(), 2);
        assert_eq!(desk.cloud.items().len(), 1);
    }
    // What is written meanwhile belongs to it.
    desk.save("My files/a.log", "and more");
    close(&mut desk);
    let copy = "My files/a (Ada's conflicted copy 2023-11-14).log";
    assert_eq!(desk.text(copy).unwrap(), "and more");
    assert_eq!(desk.text("My files/a.log").unwrap(), "from Grace");
    assert_eq!(desk.here().len(), 3);
    assert_eq!(desk.cloud.items().len(), 2);
    assert_eq!(happened(&mut desk), [(What::Conflict, copy.into())]);
}

#[test]
fn a_file_opened_at_the_last_moment_makes_one_copy() {
    // It is open only when its bytes have come, at every step after that.
    for steps in 0..40 {
        let mut desk = with(&[("a.log", "a"), ("b.log", "b")]);
        let (a, b) = (desk.there("a.log").unwrap(), desk.there("b.log").unwrap());
        desk.save("My files/a.log", "from the computer");
        desk.cloud.save(&a, b"from Grace");
        desk.cloud.save(&b, b"newer");
        let (memory, paths) = (
            desk.memory.clone(),
            ["My files/a.log", "My files/b.log"].map(|path| desk.path(path)),
        );
        let (mut fetched, mut left) = (false, steps);
        *desk.fuse.meanwhile.lock().unwrap() = Some(Box::new(move |step| {
            fetched |= step == "fetch";
            if fetched && step == "disk" {
                left -= 1;
                if left == 0 {
                    for path in &paths {
                        let _ = memory.open(path);
                    }
                }
            }
        }));
        let status = desk.run();
        assert_eq!(status.state, State::Even);
        assert!(status.troubles.iter().all(|told| told.why == Why::InUse));
        *desk.fuse.meanwhile.lock().unwrap() = None;
        close(&mut desk);
        let copy = "My files/a (Ada's conflicted copy 2023-11-14).log";
        assert_eq!(
            desk.here(),
            [
                "My files/".to_owned(),
                format!("{copy}=from the computer"),
                "My files/a.log=from Grace".to_owned(),
                "My files/b.log=newer".to_owned()
            ],
            "opened after {steps} steps"
        );
        assert_eq!(desk.cloud.items().len(), 3);
        assert_eq!(happened(&mut desk), [(What::Conflict, copy.into())]);
    }
}

#[test]
fn an_open_file_goes_to_the_trash_once_it_is_closed() {
    let mut desk = with(&[("Team/a.log", "a"), ("Team/b.txt", "b")]);
    let team = desk.there("Team").unwrap();
    open(&desk, "My files/Team/a.log");
    desk.cloud.change(&team, |item| item.trashed = true);
    let before = desk.here();
    even_but_for(&mut desk, &[("My files/Team/a.log", Why::InUse)]);
    assert_eq!(desk.here(), before);
    close(&mut desk);
    assert_eq!(desk.here(), ["My files/"]);
}

#[test]
fn an_open_file_that_may_only_be_read_makes_one_copy() {
    let mut desk = with(&[("a.log", "a")]);
    let id = desk.there("a.log").unwrap();
    open(&desk, "My files/a.log");
    desk.save("My files/a.log", "mine");
    desk.cloud.change(&id, |item| item.rights.edit = false);
    for _ in 0..3 {
        even_but_for(&mut desk, &[("My files/a.log", Why::InUse)]);
        assert_eq!(desk.here().len(), 2);
    }
    close(&mut desk);
    let copy = "a (Ada's copy 2023-11-14).log";
    assert_eq!(drive(&desk, copy).unwrap(), "mine");
    assert_eq!(desk.text("My files/a.log").unwrap(), "a");
    assert_eq!(desk.here().len(), 3);
}
