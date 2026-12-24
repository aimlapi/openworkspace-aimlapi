//! Transfers whose connection breaks in the middle.

use crate::{desk, drive, even, even_but_for, with};
use ows_sync::{
    remote::MINE,
    report::{State, Why},
    testing::desk::Desk,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const BYTES: &str = "0123456789abcdefghijklmnopqrstuvwxyz";
/// `testing/cloud.rs` carries four bytes at a time.
const PARTS: usize = BYTES.len().div_ceil(4);

/// Breaks the connection at every third of these steps. Answers how many there were.
fn breaking(desk: &Desk, step: &'static str) -> Arc<AtomicUsize> {
    let count = Arc::new(AtomicUsize::new(0));
    let (counted, cloud) = (count.clone(), desk.cloud.clone());
    *desk.fuse.meanwhile.lock().unwrap() = Some(Box::new(move |now| {
        let breaks = now == step && counted.fetch_add(1, Ordering::SeqCst) % 3 == 2;
        cloud.options.lock().unwrap().offline = breaks;
    }));
    count
}

#[test]
fn a_file_goes_on_where_it_stood() {
    // Drive says a hash of a version, or none, as for a file that was never changed.
    for no_first_hash in [false, true] {
        let mut desk = desk();
        desk.cloud.options.lock().unwrap().no_first_hash = no_first_hash;
        desk.cloud.file(MINE, "Large.txt", BYTES.as_bytes());
        let parts = breaking(&desk, "part");
        even(&mut desk);
        assert_eq!(desk.text("My files/Large.txt").unwrap(), BYTES);
        // Each part came once, but for the ones that broke.
        let broke = parts.load(Ordering::SeqCst) / 3;
        assert_eq!(parts.load(Ordering::SeqCst) - broke, PARTS);
    }
}

#[test]
fn an_upload_goes_on_where_it_stood() {
    let mut desk = with(&[("Large.txt", "small")]);
    let parts = breaking(&desk, "send");
    desk.save("My files/Large.txt", BYTES);
    even(&mut desk);
    assert_eq!(drive(&desk, "Large.txt").unwrap(), BYTES);
    let broke = parts.load(Ordering::SeqCst) / 3;
    // The last part has a name of its own.
    assert_eq!(parts.load(Ordering::SeqCst) - broke, PARTS - 1);
}

#[test]
fn a_file_that_breaks_every_time_is_left_alone_for_a_while() {
    let mut desk = with(&[("a.txt", "a")]);
    let tries = Arc::new(AtomicUsize::new(0));
    let (count, cloud) = (tries.clone(), desk.cloud.clone());
    *desk.fuse.meanwhile.lock().unwrap() = Some(Box::new(move |now| {
        let breaks = now == "part";
        count.fetch_add(usize::from(breaks), Ordering::SeqCst);
        cloud.options.lock().unwrap().offline = breaks;
    }));
    let new = desk.cloud.file(MINE, "new.txt", b"new");
    even_but_for(&mut desk, &[("My files/new.txt", Why::Interrupted)]);
    // An hour, every ten seconds.
    let tried = tries.load(Ordering::SeqCst);
    assert!((300..=362).contains(&tried), "{tried} times");
    *desk.fuse.meanwhile.lock().unwrap() = None;
    desk.cloud.options.lock().unwrap().offline = false;
    assert_eq!(desk.run().state, State::Even);
    even(&mut desk);
    assert_eq!(desk.text("My files/new.txt").unwrap(), "new");
    assert_eq!(desk.there("new.txt"), Some(new));
}

/// All of a new file arrived in Drive, and nobody here heard of it. Meanwhile it is called something else.
#[test]
fn an_upload_stays_with_its_file() {
    type Act = fn(&mut Desk);
    let meanwhile: [(Act, &str, &str); 5] = [
        (|_| {}, "Team/Draft.txt", "draft"),
        (
            |desk| desk.rename("My files/Team/Draft.txt", "My files/Plan.txt"),
            "Plan.txt",
            "draft",
        ),
        (
            |desk| {
                desk.rename("My files/Team/Draft.txt", "My files/Team/Plan.txt");
                desk.save("My files/Team/Plan.txt", "the whole plan");
            },
            "Team/Plan.txt",
            "the whole plan",
        ),
        (
            |desk| desk.rename("My files/Team", "My files/Crew"),
            "Crew/Draft.txt",
            "draft",
        ),
        (
            |desk| {
                desk.rename("My files/Team/Draft.txt", "My files/Team/Plan.txt");
                desk.restart();
            },
            "Team/Plan.txt",
            "draft",
        ),
    ];
    for (act, path, bytes) in meanwhile {
        let mut desk = with(&[("Team/Other.txt", "other")]);
        let cloud = desk.cloud.clone();
        *desk.fuse.meanwhile.lock().unwrap() = Some(Box::new(move |now| {
            // What is asked for right after the last part.
            if now == "revision_of" {
                cloud.options.lock().unwrap().offline = true;
            }
        }));
        desk.save("My files/Team/Draft.txt", "draft");
        for _ in 0..10 {
            desk.round();
        }
        assert_eq!(desk.status().state, State::Offline);
        let sent = desk.there("Team/Draft.txt").unwrap();
        *desk.fuse.meanwhile.lock().unwrap() = None;
        act(&mut desk);
        desk.cloud.options.lock().unwrap().offline = false;
        even(&mut desk);
        assert_eq!(desk.there(path), Some(sent));
        assert_eq!(drive(&desk, path).unwrap(), bytes);
        assert_eq!(desk.text(&format!("My files/{path}")).unwrap(), bytes);
        // The folder and the other file.
        assert_eq!(desk.cloud.items().len(), 3);
    }
}
