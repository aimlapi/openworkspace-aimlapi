//! A link, or another disk, in the place of something that is synced: nothing of it is gone because of that.

use crate::{drive, even, with};
use ows_sync::{
    files::Kind,
    report::{Answer, Question, State, Why},
    testing::desk::Desk,
};
use std::path::Path;

/// Somebody moves it out of the synced folder and leaves a link, or a disk is where it was.
fn replace(desk: &mut Desk, path: &str, kind: Kind) {
    let (at, away) = (desk.path(path), Path::new("/away"));
    let _ = desk.memory.delete(away);
    desk.memory.rename(&at, away).unwrap();
    desk.memory.special(&at, kind).unwrap();
    desk.hear(&[path]);
}
#[track_caller]
fn asks(desk: &mut Desk, path: &str, files: usize) {
    let path = path.to_owned();
    let question = Question::LinkHere { path, files };
    assert_eq!(desk.run().state, State::Asking(question));
}

#[test]
fn a_link_in_the_place_of_a_folder_is_asked_about() {
    for kind in [Kind::Link, Kind::Other] {
        let mut desk = with(&[("Team/a.txt", "a"), ("Team/Deep/b.txt", "b"), ("c", "c")]);
        replace(&mut desk, "My files/Team", kind);
        asks(&mut desk, "My files/Team", 2);
        assert_eq!(drive(&desk, "Team/a.txt").unwrap(), "a");
        // The same after a start, and where somebody put something new into it in Drive.
        desk.restart();
        let team = desk.there("Team").unwrap();
        desk.cloud.file(&team, "new.txt", b"new");
        asks(&mut desk, "My files/Team", 2);
        assert_eq!(drive(&desk, "Team/Deep/b.txt").unwrap(), "b");

        desk.engine().answer(Answer::Back).unwrap();
        let status = desk.run();
        assert_eq!(status.state, State::Even);
        assert_eq!(status.troubles.len(), 1);
        assert_eq!(status.troubles[0].why, Why::NoFile);
        let there = desk.here();
        assert!(there.contains(&"My files/Team (2)/Deep/b.txt=b".to_owned()));
        assert!(there.contains(&"My files/Team (2)/new.txt=new".to_owned()));
        assert_eq!(desk.cloud.items().len(), 6);
    }
}

#[test]
fn what_is_behind_a_link_goes_when_the_person_says_so() {
    let mut desk = with(&[("Team/a.txt", "a"), ("b.txt", "b"), ("c.txt", "c")]);
    replace(&mut desk, "My files/Team", Kind::Link);
    asks(&mut desk, "My files/Team", 1);
    desk.engine().answer(Answer::Go).unwrap();
    // A file alone, asked about on its own.
    replace(&mut desk, "My files/b.txt", Kind::Link);
    asks(&mut desk, "My files/b.txt", 1);
    assert!(desk.there("Team").is_none());
    assert_eq!(drive(&desk, "b.txt").unwrap(), "b");
    desk.engine().answer(Answer::Go).unwrap();
    assert_eq!(desk.run().state, State::Even);
    assert!(desk.there("b.txt").is_none());
    // Without a link in its place, a removal is one.
    desk.delete("My files/c.txt");
    assert_eq!(desk.run().state, State::Even);
    assert!(desk.there("c.txt").is_none());
}

#[test]
fn a_link_in_the_place_of_a_kept_folder_or_of_all_of_it_removes_nothing() {
    let mut desk = with(&[("a.txt", "a"), ("b.txt", "b")]);
    replace(&mut desk, "My files", Kind::Link);
    let question = desk.run().state;
    assert!(matches!(
        question,
        State::Asking(Question::PlaceGoneHere { .. })
    ));
    assert_eq!(drive(&desk, "a.txt").unwrap(), "a");

    let mut desk = with(&[("a.txt", "a"), ("b.txt", "b")]);
    let root = desk.path("");
    replace(&mut desk, "", Kind::Link);
    desk.engine().step();
    assert_eq!(desk.status().state, State::Asking(Question::FolderGone));
    assert!(!desk.engine().moved_to(&root).unwrap());
    assert!(desk.engine().moved_to(Path::new("/away")).unwrap());
    even(&mut desk);
    assert_eq!(desk.cloud.items().len(), 2);
}

#[test]
fn a_folder_moved_elsewhere_in_the_synced_one_is_a_move() {
    let mut desk = with(&[("Team/a.txt", "a"), ("Old/b.txt", "b")]);
    let team = desk.there("Team").unwrap();
    desk.rename("My files/Team", "My files/Old/Team");
    let place = desk.path("My files/Team");
    desk.memory.special(&place, Kind::Link).unwrap();
    desk.hear(&["My files/Team"]);
    assert_eq!(desk.run().state, State::Even);
    assert_eq!(desk.there("Old/Team"), Some(team));
}
