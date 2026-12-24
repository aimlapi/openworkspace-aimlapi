//! A file that says of itself that a model made it. People are told wherever it stands in a conversation.

use crate::{Sample, folder, open, tours};
use ows_ui::Language;
use std::time::Duration;

tours!(marked);

fn marked(look: &str, language: Language, mark: &str) {
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    // The same drawing twice: `made.png` carries the marks of C2PA, GB 45438 and IPTC.
    let folder = folder(mark);
    let (made, plain) = (folder.join("made.png"), folder.join("van.png"));
    std::fs::write(&made, include_bytes!("made.png")).unwrap();
    std::fs::write(&plain, include_bytes!("van.png")).unwrap();

    let mut tour = open("chat-marked", look, language).unwrap();
    let room = format!("room {}", sample.name);
    tour.wait(&room);
    tour.click(&room);
    tour.wait("field");
    tour.click("field");
    tour.drop_files(vec![plain], "composer", |_| {});
    tour.wait("attached van.png");
    tour.write("Drawn by hand");
    tour.keys("enter");
    tour.wait("access");
    tour.click("confirm");
    tour.wait("message Drawn by hand");
    tour.pass(Duration::from_millis(800));
    assert!(!tour.sees("machine-made"), "nothing says so of this one");
    tour.drop_files(vec![made], "composer", |_| {});
    tour.wait("attached made.png");
    tour.write("Drawn by a model");
    tour.keys("enter");
    tour.wait("access");
    tour.click("confirm");
    tour.wait("message Drawn by a model");
    tour.wait("machine-made");
    tour.pass(Duration::from_millis(800));
    tour.hover("machine-made");
    tour.pass(Duration::from_millis(900));
    tour.shot("file");
}
