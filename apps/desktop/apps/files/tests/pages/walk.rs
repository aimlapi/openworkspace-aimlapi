//! The files in the tabs of the app.

use ows_client::Api;
use ows_ui::{Language, Route, Workspace};
use ows_web::testing::{Stage, Stages, browsed, play};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    time::Duration,
};

async fn at(stages: &Stages, look: &str, language: Language) -> Stage {
    let entries = vec![ows_files::entry()];
    stages
        .shell("files", look, language, (1280., 800.), entries)
        .await
}
fn api(stage: &Stage) -> Api {
    stage.update(|_, cx| Workspace::of(cx).api.clone())
}
fn call(api: &Api, id: &str, input: Value) -> Value {
    api.call_value(id, &input)
        .unwrap_or_else(|error| panic!("{id}: {error}"))
}
/// A file of the test's own, and its name.
fn make(api: &Api, kind: &str) -> (String, String) {
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
    let name = format!("Files {kind} {}", now.as_millis());
    let input = json!({ "kind": kind, "name": name });
    let made = call(api, "office.document.create", input);
    (made["id"].as_str().unwrap().to_owned(), name)
}
/// Sends `page.pdf` as the workspace takes files.
fn upload(api: &Api) -> (String, String) {
    const PDF: &[u8] = include_bytes!("../page.pdf");
    const SUM: &str = "728124d9f6225e10b7b849df14e41c58a167ef896ede097959c87c6984241a9f";
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
    let name = format!("Files pdf {}.pdf", now.as_millis());
    let input =
        json!({ "name": name, "mediaType": "application/pdf", "size": PDF.len(), "sha256": SUM });
    let begun = call(api, "drive.upload.start", input);
    let address = api.address().to_string();
    let host = address.trim_start_matches("http://");
    let path = begun["url"].as_str().unwrap();
    let path = path.strip_prefix(&address).unwrap_or(path);
    let cookie = std::fs::read_to_string(std::env::var("OWS_TOUR_COOKIE").unwrap()).unwrap();
    let mut wire = std::net::TcpStream::connect(host).unwrap();
    let head = format!(
        "PATCH {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: {address}\r\nCookie: {}\r\nConnection: close\r\n\
         Upload-Offset: 0\r\nContent-Type: application/offset+octet-stream\r\nContent-Length: {}\r\n\r\n",
        cookie.trim(),
        PDF.len()
    );
    wire.write_all(head.as_bytes()).unwrap();
    wire.write_all(PDF).unwrap();
    let mut answer = String::new();
    wire.read_to_string(&mut answer).unwrap();
    let input = json!({ "upload": begun["id"] });
    let done = call(api, "drive.upload.get", input);
    let file = done["fileId"]
        .as_str()
        .unwrap_or_else(|| panic!("{answer}"));
    (file.to_owned(), name)
}
fn trash(api: &Api, id: &str) {
    call(api, "drive.file.trash", json!({ "id": id }));
}
fn text_of(api: &Api, id: &str) -> String {
    call(api, "office.doc.read", json!({ "id": id })).to_string()
}
fn go(stage: &Stage, route: Route) {
    stage.update(|window, cx| ows_ui::open(route, window, cx));
}

/// The language of the workspace's own person, which the pages follow: Chinese where `OWS_LANGUAGE` says so.
fn language() -> Language {
    match std::env::var("OWS_LANGUAGE").as_deref() {
        Ok("zh") => Language::Chinese,
        _ => Language::English,
    }
}

/// Files side by side: typing in one, another beside it, their names, links into them, and closing right after typing.
async fn tabs(stages: &Stages) {
    let stage = at(stages, "google:light", language()).await;
    let api = api(&stage);
    stage.click("card files").await;
    stage.wait("empty").await;
    stage.shot("none").await;

    let (doc, name) = make(&api, "doc");
    go(&stage, Route::of(["file", &doc]));
    stage.wait(&format!("tab {name}")).await;
    let page = stage.page().await;
    page.wait("document.querySelector('canvas')").await;
    stage.pass(Duration::from_millis(1500)).await;
    page.click_into_text(400., 250.).await;
    stage.write("Agenda for Monday").await;
    stage
        .until("the text in the workspace", async || {
            text_of(&api, &doc)
                .contains("Agenda for Monday")
                .then_some(())
        })
        .await;

    // A comment, and the link a notification has for it, in the file that is open already.
    let said = call(
        &api,
        "office.comment.add",
        json!({ "id": doc, "quote": "Agenda", "text": "Shall we start earlier?" }),
    );
    let comment = said["commentId"].as_str().unwrap();
    go(&stage, Route::of(["file", &doc]).with("commentId", comment));
    stage
        .page()
        .await
        .wait("document.body.innerText.includes('Shall we start earlier?')")
        .await;
    stage.shot("comment").await;

    // Another file beside it.
    let (sheet, sheets_name) = make(&api, "sheet");
    go(&stage, Route::of(["file", &sheet]));
    stage.wait(&format!("tab {sheets_name}")).await;
    stage
        .page()
        .await
        .wait("document.querySelector('canvas')")
        .await;
    stage.pass(Duration::from_millis(1500)).await;
    stage.shot("two").await;

    // The page renames the file, and the tab follows.
    let renamed = format!("{sheets_name} b");
    let input = json!({ "id": sheet, "name": renamed });
    call(&api, "drive.file.update", input);
    stage.wait(&format!("tab {renamed}")).await;

    stage.click("more").await;
    stage.wait("zoom-in").await;
    stage.shot("menu").await;
    stage.click("copy-link").await;
    let copied = stage.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert!(copied.unwrap().ends_with(&format!("/#/file/{sheet}")));
    browsed();
    stage.click("browser").await;
    assert!(browsed()[0].ends_with(&format!("/#/file/{sheet}")));

    // Back to the text, and closed while the last word is still on its way.
    stage.click(&format!("tab {name}")).await;
    let page = stage.page().await;
    page.click_into_text(400., 250.).await;
    stage.write(" soon").await;
    stage.click(&format!("close {name}")).await;
    stage.wait_gone(&format!("tab {name}")).await;
    assert!(
        text_of(&api, &doc).contains(" soon"),
        "{}",
        text_of(&api, &doc)
    );
    stage.key("cmd-w").await;
    stage.wait("empty").await;
    trash(&api, &doc);
    trash(&api, &sheet);
    stage.close();
}

/// More files than stay awake, of every kind there is.
async fn kinds(stages: &Stages) {
    let stage = at(stages, "slack.plum:dark", language()).await;
    let api = api(&stage);
    let mut made = vec![];
    for kind in ["doc", "smartdoc", "sheet", "slide", "base", "board"] {
        let (id, name) = make(&api, kind);
        go(&stage, Route::of(["file", &id]));
        stage.wait(&format!("tab {name}")).await;
        stage
            .page()
            .await
            .wait("document.querySelector('canvas, [contenteditable=true]')")
            .await;
        stage.pass(Duration::from_secs(2)).await;
        stage.shot(kind).await;
        made.push((id, name));
    }
    // One that was made elsewhere and is only uploaded.
    let (pdf, name) = upload(&api);
    go(&stage, Route::of(["file", &pdf]));
    stage.wait(&format!("tab {name}")).await;
    let page = stage.page().await;
    page.wait("document.body.innerText.includes('PDF')").await;
    stage.pass(Duration::from_secs(2)).await;
    stage.shot("pdf").await;
    // The strip is full, and the shown tab is wholly in it.
    let (tab, more) = (
        stage.wait(&format!("tab {name}")).await,
        stage.wait("browser").await,
    );
    assert!(tab.right() <= more.left(), "{tab:?} {more:?}");
    stage.wait(&format!("close {name}")).await;
    trash(&api, &pdf);
    // The first one was put away, and comes back.
    go(&stage, Route::of(["file", &made[0].0]));
    stage.wait(&format!("tab {}", made[0].1)).await;
    stage
        .page()
        .await
        .wait("document.querySelector('canvas')")
        .await;
    for (id, _) in made {
        trash(&api, &id);
    }
    stage.close();
}

/// What a comment says goes into a project from the page itself, which has the button and the dialog for it. The way to
/// the project leaves the page, and the client opens it.
async fn evidence(stages: &Stages) {
    let stage = at(stages, "slack:light", language()).await;
    let api = api(&stage);
    let (doc, name) = make(&api, "doc");
    let input = json!({ "id": doc, "text": "The crane comes at ten." });
    call(&api, "office.doc.write", input);
    let made = call(&api, "projects.project.create", json!({ "title": name }));
    let project = made["id"].as_str().unwrap();
    // The project the file belongs to is chosen already when the dialog opens.
    let file = json!({ "workspace": "default", "type": "drive.file", "id": doc });
    let input =
        json!({ "projectId": project, "resource": file, "bindingRole": "primary_artifact" });
    call(&api, "projects.project.bind", input);
    let input = json!({ "id": doc, "quote": "crane", "text": "Is ten too early?" });
    let said = call(&api, "office.comment.add", input);
    let comment = said["commentId"].as_str().unwrap();
    go(&stage, Route::of(["file", &doc]).with("commentId", comment));
    let page = stage.page().await;
    page.wait("document.body.innerText.includes('Is ten too early?')")
        .await;
    stage.pass(Duration::from_millis(800)).await;
    // The editor shows what can be done with a comment while the mouse is over it: its menu is the last of them.
    let said = "document.querySelector('[id^=PANEL-] .univer-max-h-80 > :first-child')";
    page.click(said).await;
    let menu = format!("[...({said}?.querySelectorAll('button[aria-haspopup]') ?? [])].pop()");
    page.click(&menu).await;
    let offer = "document.querySelector('[data-testid=office-comment-use-as-evidence]')";
    page.wait(offer).await;
    stage.shot("comment-menu").await;
    page.click(offer).await;
    let add = "document.querySelector('.psect-primary:not(:disabled)')";
    page.wait(add).await;
    stage.shot("comment-to-project").await;
    page.click(add).await;
    let there = "document.querySelector('.psect-dialog a')";
    page.wait(there).await;
    stage.shot("comment-added").await;
    let kept = call(
        &api,
        "projects.project.get",
        json!({ "projectId": project }),
    );
    let mut kept = kept["bindings"].as_array().unwrap().iter();
    assert!(
        kept.any(|one| one["communication"]["anchor"]["quote"]["exact"] == "Is ten too early?")
    );
    browsed();
    page.click(there).await;
    let address = format!("/#/projects/p/{project}?section=communication");
    let left = stage
        .until("the way to the project", async || browsed().pop())
        .await;
    assert!(left.ends_with(&address), "{left}");

    let input = json!({ "projectId": project });
    let version = call(&api, "projects.project.archive", input)["version"].take();
    let input = json!({ "projectId": project, "expectedVersion": version });
    call(&api, "projects.project.remove", input);
    trash(&api, &doc);
    stage.close();
}

/// A recording of a meeting, which a walk cannot make by itself: `OWS_TOUR_RECORDING` names one that is there to be read.
async fn recording(stages: &Stages) {
    let Ok(id) = std::env::var("OWS_TOUR_RECORDING") else {
        return;
    };
    let stage = at(stages, "slack:light", language()).await;
    go(&stage, Route::of(["file", &id]));
    let page = stage.page().await;
    let media = "document.querySelector('video, audio')";
    page.wait(media).await;
    stage.pass(Duration::from_millis(1500)).await;
    stage.shot("recording").await;
    page.wait(&format!("(() => {{ const it = {media}; it.muted = true; it.play().catch(() => 0); return it.currentTime > 0.2 }})()"))
        .await;
    stage.shot("recording-plays").await;
    stage.close();
}

pub fn main() {
    let part = std::env::args().nth(1);
    play(async move |stages| {
        macro_rules! run {
            ($($name:ident)*) => {$(
                if part.as_deref().is_none_or(|part| part == stringify!($name)) {
                    $name(stages).await;
                    println!("{} ... ok", stringify!($name));
                }
            )*};
        }
        run!(tabs kinds evidence recording);
    });
}
