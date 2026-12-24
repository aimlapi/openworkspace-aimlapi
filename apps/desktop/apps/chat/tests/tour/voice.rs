//! Speaking: a voice message in a conversation and in a thread, heard again, and words that are spoken into the field.
//! The microphone and the speaker are pretended ones. Dictation needs a workspace with a speech model; where there is
//! none the button only records, as in the page.

use crate::{Sample, ask, open, script, tours};
use ows_ui::{Language, tour::Tour, voice::Clip};
use serde_json::json;
use std::time::Duration;

tours!(voice);

fn voice(look: &str, language: Language, mark: &str) {
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    let asked = json!({ "use": "chat.voice" });
    let hears = ask(&sample.me, "models.voice.get", asked)["state"] == "ready";
    let root = sample.say(&sample.other, "When does the boat leave?");
    let mut tour = open("chat-voice", look, language).unwrap();
    let room = format!("room {}", sample.name);
    tour.wait(&room);
    tour.click(&room);
    let said = "message When does the boat leave?";
    tour.wait(said);
    tour.wait("voice-record");
    tour.pass(Duration::from_secs(1));
    assert_eq!(tour.sees("voice-mode"), hears);
    tour.shot("still");

    // Recorded, heard first, and sent with what it answers.
    tour.hover(said);
    tour.click("button act quote");
    tour.wait("above-field");
    tour.click("voice-record");
    tour.wait("voice-stop");
    assert!(!tour.sees("send") && !tour.sees("emoji"));
    tour.pass(Duration::from_secs(2));
    tour.shot("records");
    tour.click("voice-stop");
    tour.wait("voice-listen");
    tour.click("voice-listen");
    tour.wait("voice-pause");
    tour.wait("voice-listen");
    tour.shot("recorded");
    tour.click("voice-send");
    tour.wait("voice-play");
    tour.wait("emoji");
    let sent = sample.last();
    let voice = &sent["voice"];
    assert_eq!(voice["mediaType"], "audio/wav");
    assert!(voice["seconds"].as_f64().unwrap() > 1.5, "{voice}");
    assert!(voice["waveform"].as_array().unwrap().len() > 10, "{voice}");
    assert_eq!(sent["quote"]["message"], root["id"], "{sent}");
    assert_eq!(sent["sender"]["id"], sample.ada.as_str());
    tour.click("voice-play");
    tour.wait("voice-pause");
    tour.pass(Duration::from_millis(900));
    tour.shot("plays");
    tour.click("voice-pause");
    if hears {
        tour.wait("transcript");
        tour.click("transcript");
        tour.pass(Duration::from_millis(400));
        tour.shot("transcript");
    }

    // The same in a thread, sent while it still records.
    let message = root["id"].as_str().unwrap().to_owned();
    tour.hover(said);
    tour.click("button act thread");
    tour.wait("thread-field");
    tour.pass(Duration::from_millis(600));
    // The thread is drawn last, and so its button is the one of this name.
    tour.click("voice-record");
    tour.wait("voice-stop");
    tour.pass(Duration::from_millis(1200));
    tour.shot("thread");
    tour.click("voice-send");
    tour.until("the reply is there", |_| {
        let replies = sample.replies(&message);
        replies
            .iter()
            .any(|reply| !reply["voice"].is_null())
            .then_some(())
    });
    tour.wait("thread-send");
    tour.pass(Duration::from_millis(600));
    tour.shot("replied");
    tour.click("close-thread");
    tour.wait_gone("thread-field");
    if hears {
        dictates(&sample, &mut tour);
    }

    // Sound that is attached is played where it stands, and this client writes such files itself.
    let sound =
        (0..24_000).map(|at: i32| ((at % 60 - 30) * (at / 4)).clamp(-16_000, 16_000) as i16);
    let file = crate::folder(mark).join("horn.wav");
    tour.click("field");
    std::fs::write(&file, &*Clip::of(sound.collect()).wav).unwrap();
    tour.drop_files(vec![file], "composer", |_| {});
    tour.wait("attached horn.wav");
    tour.write("The horn");
    tour.keys("enter");
    tour.wait("access");
    tour.click("confirm");
    tour.wait("message The horn");
    tour.wait("file horn.wav");
    tour.wait("voice-play");
    tour.pass(Duration::from_millis(600));
    tour.click("voice-play");
    tour.wait("voice-pause");
    tour.pass(Duration::from_millis(500));
    tour.shot("attached");
}

/// Words that are spoken into the field, read there, and sent like any others. The stand-in for a model hears them only
/// once all was said, so that none are seen before; another engine tells them as they come.
fn dictates(sample: &Sample, tour: &mut Tour) {
    tour.click("voice-mode");
    tour.wait("mode-dictate");
    tour.shot("choice");
    tour.click("mode-dictate");
    tour.wait("dictate");
    tour.click("field");
    tour.write("Good news:");
    tour.click("dictate");
    tour.wait("dictate-stop");
    tour.pass(Duration::from_secs(2));
    let text = "The boat leaves at noon.";
    let part = json!({
        "id": 0, "seek": 0, "start": 0, "end": 2, "text": text, "tokens": [1], "temperature": 0,
        "avg_logprob": -0.3, "compression_ratio": 1, "no_speech_prob": 0,
    });
    let heard = json!({ "text": text, "language": "en", "duration": 2, "segments": [part] });
    let heard = json!([{ "transcript": heard }]);
    let listening = if script("whisper-1", heard) {
        "dictate-said"
    } else {
        "dictate-words"
    };
    tour.wait(listening);
    tour.shot("dictates");
    tour.click("dictate-stop");
    tour.wait("send");
    tour.pass(Duration::from_millis(400));
    tour.shot("dictated");
    tour.keys("enter");
    let text = "Good news: The boat leaves at noon.";
    tour.wait(&format!("message {text}"));
    assert_eq!(sample.last()["text"], text);
    // By the keys: it begins, and what was said is forgotten.
    tour.click("field");
    tour.keys("secondary-shift-s");
    tour.wait("dictate-stop");
    tour.wait(listening);
    tour.keys("escape");
    tour.wait("send");
    tour.write("Bring a coat.");
    tour.keys("enter");
    tour.wait("message Bring a coat.");
    // The choice is kept for the next conversation.
    tour.click("voice-mode");
    tour.wait("mode-record");
    tour.click("mode-record");
    tour.wait("voice-record");
}
