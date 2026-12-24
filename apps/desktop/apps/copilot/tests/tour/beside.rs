//! What Copilot does with a file, a folder or a mailbox without an editor open, and setting the organization up with it.

use crate::{
    looks,
    support::{answers, call, entry, fill, go, script, stamp, start, trash, until, upload},
};
use ows_ui::Language;
use serde_json::{Value, json};
use std::time::Duration;

const SOON: Duration = Duration::from_millis(600);

/// The smallest PDF that holds a line of text on each page.
fn pdf(pages: &[&str]) -> Vec<u8> {
    let kids = (0..pages.len()).map(|at| format!("{} 0 R", 4 + at * 2));
    let kids = kids.collect::<Vec<_>>().join(" ");
    let mut parts = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for (at, text) in pages.iter().enumerate() {
        let words = 5 + at * 2;
        parts.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {words} 0 R >>"));
        let words = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
        let size = words.len();
        parts.push(format!("<< /Length {size} >>\nstream\n{words}\nendstream"));
    }
    let mut out = "%PDF-1.4\n".to_owned();
    let mut starts = vec![];
    for (at, part) in parts.iter().enumerate() {
        starts.push(out.len());
        out += &format!("{} 0 obj\n{part}\nendobj\n", at + 1);
    }
    let (table, count) = (out.len(), parts.len() + 1);
    out += &format!("xref\n0 {count}\n0000000000 65535 f \n");
    for start in starts {
        out += &format!("{start:010} 00000 n \n");
    }
    out += &format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
    out.into_bytes()
}

/// Asks a PDF, has it told in short, and has it spoken.
fn reads(look: &str, language: Language) {
    let Some(mut tour) = start("copilot-pdf", look, language) else {
        return;
    };
    let mark = stamp();
    let name = format!("Acceptance {mark}.pdf");
    let pages = [
        "The pilot is accepted when scrap stays below 2 percent for four weeks.",
        "Sign-off is with the plant manager.",
    ];
    let id = upload(&name, "application/pdf", &pdf(&pages));
    go(&mut tour, "copilot/tools");
    tour.wait("tool pdf");
    tour.click("tool pdf");
    tour.wait(&format!("pdf {name}"));
    tour.pass(SOON);
    tour.shot("list");
    tour.click(&format!("pdf {name}"));
    tour.wait("question");
    tour.pass(SOON);
    tour.shot("open");
    let answer = json!({
        "answer": "When scrap stays below **2 percent** for four weeks. The plant manager signs.",
        "citations": [
            { "page": 1, "excerpt": "scrap stays below 2 percent for four weeks" },
            { "page": 2, "excerpt": "Sign-off is with the plant manager" },
        ],
    });
    script(json!([{ "text": answer.to_string() }]));
    fill(
        &mut tour,
        "question",
        "When is the pilot accepted, and who signs?",
    );
    tour.click("ask-pdf");
    tour.wait("pages");
    tour.pass(SOON);
    tour.shot("answer");
    let short = json!({
        "answer": "Two pages: what the pilot has to reach, and who signs for it.",
        "citations": [{ "page": 1, "excerpt": "The pilot is accepted" }],
    });
    script(json!([{ "text": short.to_string() }]));
    tour.click("summarize-pdf");
    // The answer before goes, and what is below moves until the new one is there.
    tour.wait_gone("pages");
    tour.wait("pages");
    tour.pass(SOON);
    tour.shot("summary");
    let spoken = json!({
        "summary": "The pilot is accepted when scrap stays below two percent for four weeks.",
        "citations": [{ "page": 1, "excerpt": "four weeks" }],
    });
    script(json!([{ "text": spoken.to_string() }]));
    tour.bring("speak-pdf");
    tour.click("speak-pdf");
    tour.wait("pdf-spoken");
    tour.pass(SOON);
    tour.bring("pdf-spoken");
    tour.click("voice-play");
    tour.wait("voice-pause");
    tour.shot("spoken");
    let found = || call("drive.file.search", json!({ "query": mark }))["files"].clone();
    for file in found().as_array().unwrap() {
        trash(file["id"].as_str().unwrap());
    }
    until("the file is gone", || {
        found().as_array().unwrap().is_empty()
    });
    assert!(!id.is_empty());
}

/// Has files put in order: what goes where is seen, and each file stays where it is unless one agrees.
fn orders(look: &str, language: Language) {
    let Some(mut tour) = start("copilot-organize", look, language) else {
        return;
    };
    let mark = stamp();
    let folder = call(
        "drive.folder.create",
        json!({ "name": format!("Inbox {mark}") }),
    );
    let folder = folder["id"].as_str().unwrap().to_owned();
    let made = |name: &str| {
        let input = json!({ "kind": "doc", "name": name, "folder": folder, "text": name });
        let made = call("office.document.create", input);
        made["id"].as_str().unwrap().to_owned()
    };
    let files = [
        made("Invoice 1042"),
        made("Invoice 1043"),
        made("Shift notes"),
    ];
    go(&mut tour, &format!("copilot/organize?folder={folder}"));
    tour.wait("wishes");
    tour.pass(SOON);
    tour.shot("begin");
    let into = |file: &str, why: &str| json!({ "fileId": file, "targetNewFolderTempId": "bills", "reason": why });
    let order = json!({
        "summary": "The two invoices go into a folder of their own.",
        "newFolders": [{ "tempId": "bills", "name": "Invoices", "parentId": folder }],
        "actions": [into(&files[0], "An invoice of December"), into(&files[1], "An invoice of December")],
    });
    script(json!([{ "text": order.to_string() }]));
    fill(&mut tour, "wishes", "Invoices together");
    tour.click("preview-order");
    tour.wait("order");
    tour.pass(SOON);
    tour.shot("order");
    let at = |file: &str| entry(file)["parentId"].clone();
    assert_eq!(at(&files[0]), folder.as_str(), "a preview moves nothing");
    // One of them stays.
    tour.click("agree Invoice 1043");
    tour.pass(SOON);
    tour.shot("chosen");
    tour.click("apply-order");
    tour.wait("ordered");
    tour.pass(SOON);
    tour.shot("done");
    assert_ne!(at(&files[0]), folder.as_str(), "what was agreed to is done");
    assert_eq!(at(&files[1]), folder.as_str(), "and nothing else");
    assert_eq!(at(&files[2]), folder.as_str());
    trash(&folder);
}

/// Asks for something that was once in the mail.
fn remembers(look: &str, language: Language) {
    let Some(mut tour) = start("copilot-mailbox", look, language) else {
        return;
    };
    let boxes = call("mail.mailbox.list", json!({}));
    if boxes["mailboxes"].as_array().is_none_or(Vec::is_empty) {
        return eprintln!("skipped: nobody has a mailbox here");
    }
    go(&mut tour, "copilot/mailbox");
    tour.wait("question");
    tour.pass(SOON);
    tour.shot("begin");
    let term = json!({ "text": json!({ "term": "Cedar" }).to_string() });
    let said = json!({ "text": json!({ "source": 1, "excerpt": "on 3 June" }).to_string() });
    script(json!([term, said]));
    fill(&mut tour, "question", "When does Cedar ship?");
    tour.keys("enter");
    tour.wait("mail-answer");
    tour.pass(SOON);
    tour.shot("answer");
    let nothing = json!({ "text": json!({ "term": "Birch-0000" }).to_string() });
    script(json!([nothing]));
    fill(&mut tour, "question", "When does Birch ship?");
    tour.click("ask-mailbox");
    tour.wait("mail-nothing");
    tour.pass(SOON);
    tour.shot("nothing");
}

/// Copilot is off: an administrator reads which model hears them, turns it on, and has the organization set up.
fn sets_up(look: &str, language: Language) {
    let Some(mut tour) = start("copilot-setup", look, language) else {
        return;
    };
    let feature = || {
        let list = call("models.feature.list", json!({}));
        let all = list["features"].as_array().unwrap().iter();
        let mut mine = all.filter(|one| one["id"] == "copilot.assistant");
        mine.next().expect("the assistant").clone()
    };
    let is_on = |feature: &Value| feature["enabled"] == true;
    let version = feature()["version"].clone();
    let off = json!({ "feature": "copilot.assistant", "expectedVersion": version });
    call("models.feature.disable", off);
    go(&mut tour, "copilot/setup");
    tour.wait("enable-copilot");
    tour.pass(SOON);
    tour.shot("off");
    assert!(!is_on(&feature()), "looking turns nothing on");
    tour.click("enable-copilot");
    until("the assistant is on", || is_on(&feature()));
    tour.wait("welcome");
    tour.pass(SOON);
    tour.shot("welcome");
    let mark = stamp();
    let plan = "Tell me three things first:\n\n1. What does your organization do?\n2. How many people will work here?\n3. Which language do they write in?";
    answers(&mark, [json!({ "text": plan })]);
    tour.click("field");
    tour.write(&format!("Help me set up the workspace {mark}"));
    tour.keys("enter");
    tour.wait("copy-answer");
    tour.pass(SOON);
    tour.shot("asked");
}

looks! {
    beside_pdf: reads;
    beside_order: orders;
    beside_mail: remembers;
    beside_setup: sets_up;
}
