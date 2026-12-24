//! Questions to one PDF of the Drive, its summary, and the summary as speech. Every answer says which pages it is from.
//! `#/copilot/pdf` lists the PDFs, `#/copilot/pdf/<file>` is about one of them.

use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    input::{Textarea, TextareaState},
};
use ows_api::drive::{
    FileSearch, FileSearchInput, PdfAsk, PdfAskInput, PdfAskOutput, PdfSpoken, PdfSpokenInput,
    PdfSpokenOutput, file_search::File,
};
use ows_client::Api;
use ows_ui::{
    Named, Off, Paints, Route, When, Words,
    board::{Board, Body, Reading, Sheet, press, press_first, reading},
    cards::{block, front, line, lines},
    fields::tick,
    markdown::markdown,
    open,
    parts::{Parts, card, chip, column, empty, quiet, row},
    voice::Player,
};
use serde::Deserialize;

/// How many of the PDFs are listed, the last changed first.
const MANY: i64 = 100;

#[derive(Deserialize)]
struct Known {
    name: String,
}

/// What an address is about: one PDF by its name, or the PDFs one can choose from.
pub enum Read {
    One(String),
    Many(Vec<File>),
}

pub struct Pdf {
    question: Entity<TextareaState>,
    /// The file that what follows is about.
    of: Option<String>,
    answer: Option<PdfAskOutput>,
    spoken: Option<(PdfSpokenOutput, Entity<Player>)>,
    /// Whether the speech is kept in the Drive too.
    keeps: bool,
    /// What the person waits for.
    does: &'static str,
}

impl Pdf {
    pub fn new(window: &mut Window, cx: &mut Context<Board<Self>>) -> Self {
        let hint = cx.text("copilot.drivePdf.questionPlaceholder");
        let question = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .placeholder(hint)
        });
        Self {
            question,
            of: None,
            answer: None,
            spoken: None,
            keeps: false,
            does: "",
        }
    }
}

fn ask(board: &mut Board<Pdf>, whole: bool, window: &mut Window, cx: &mut Context<Board<Pdf>>) {
    let question = board.sheet.question.read(cx).value().trim().to_owned();
    let Some(id) = board.sheet.of.clone() else {
        return;
    };
    if question.is_empty() && !whole {
        return;
    }
    let input = PdfAskInput {
        id: id.clone(),
        mode: Some(if whole { "summarize" } else { "ask" }.into()),
        question: (!whole).then_some(question),
        ..Default::default()
    };
    board.sheet.does = if whole { "summarize" } else { "ask" };
    board.sheet.answer = None;
    let work = move |api: &Api| api.call::<PdfAsk>(&input);
    board.act_then(window, cx, work, move |board, answer, _, _| {
        if board.sheet.of == Some(id) {
            board.sheet.answer = Some(answer);
        }
    });
}

fn speak(board: &mut Board<Pdf>, window: &mut Window, cx: &mut Context<Board<Pdf>>) {
    let Some(id) = board.sheet.of.clone() else {
        return;
    };
    let input = PdfSpokenInput {
        id: id.clone(),
        save_to_drive: Some(board.sheet.keeps),
        ..Default::default()
    };
    board.sheet.does = "spoken";
    board.sheet.spoken = None;
    let work = move |api: &Api| api.call::<PdfSpoken>(&input);
    board.act_then(window, cx, work, move |board, mut spoken, _, cx| {
        if board.sheet.of.as_ref() != Some(&id) {
            return;
        }
        let recording = (std::mem::take(&mut spoken.audio), spoken.media_type.clone());
        let player = cx.new(|cx| {
            let place = Route::of(["file", &id]);
            Player::new(None, vec![], move |_| Ok(recording.clone()), cx).or_in_browser(place)
        });
        board.sheet.spoken = Some((spoken, player));
    });
}

/// The pages an answer is from, each with its words.
fn pages<'a>(all: impl Iterator<Item = (i64, &'a str)>, cx: &App) -> Option<AnyElement> {
    let paint = cx.paint();
    let rows = all.map(|(page, words)| {
        let page = cx.text_with("copilot.drivePdf.pageBadge", &[("page", page.into())]);
        let page = chip(page, paint.primary_container, paint.on_primary_container);
        let words = quiet(words.to_owned(), cx).flex_1().min_w_0();
        row().items_start().gap(px(8.)).child(page).child(words)
    });
    let rows: Vec<_> = rows.collect();
    if rows.is_empty() {
        return None;
    }
    let title = quiet(cx.text("copilot.drivePdf.citations"), cx);
    let pages = column().relative().gap(px(8.)).child(title).children(rows);
    Some(pages.named("pages").into_any_element())
}

impl Sheet for Pdf {
    type Read = Read;

    fn read(&self, at: &Route, _: &App) -> Reading<Read> {
        let id = at.part(0).map(str::to_owned);
        reading(move |api| match id {
            Some(id) => {
                let file = api.get::<Known>(&format!("/workspace-api/files/{id}"))?;
                Ok(Read::One(file.name))
            }
            None => {
                let found = api.call::<FileSearch>(&FileSearchInput {
                    r#type: Some("pdf".into()),
                    sort: Some("modifiedAt".into()),
                    order: Some("desc".into()),
                    limit: Some(MANY),
                    ..Default::default()
                })?;
                Ok(Read::Many(found.files))
            }
        })
    }
    fn title(&self, read: Option<&Read>, cx: &App) -> SharedString {
        match read {
            Some(Read::One(name)) => name.into(),
            _ => cx.text("copilot.drivePdf.askTitle"),
        }
    }
    fn lead(&self, cx: &App) -> Option<SharedString> {
        Some(cx.text("copilot.pdf.lead"))
    }
    fn actions(board: &Board<Self>, read: &Read, cx: &mut Context<Board<Self>>) -> Parts {
        let (Read::One(_), Some(id)) = (read, board.sheet.of.clone()) else {
            return vec![];
        };
        let other = press("other-pdf", "copilot.pdf.other", cx)
            .on_click(|_, window, cx| open(Route::of(["copilot", "pdf"]), window, cx));
        let file = press("open-pdf", "copilot.pdf.open", cx)
            .on_click(move |_, window, cx| open(Route::of(["drive", "preview", &id]), window, cx));
        vec![other.into_any_element(), file.into_any_element()]
    }

    fn went(board: &mut Board<Self>, _: &mut Window, cx: &mut Context<Board<Self>>) {
        let of = board.at.part(0).map(str::to_owned);
        if board.sheet.of != of {
            board.sheet.of = of;
            (board.sheet.answer, board.sheet.spoken) = (None, None);
            board.read = ows_ui::Loaded::Waiting;
            cx.notify();
        }
    }

    fn draw(
        board: &Board<Self>,
        read: &Read,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let parts = match read {
            Read::Many(files) => vec![listed(files, cx)],
            Read::One(_) => vec![asked(board, cx), spoken(board, cx)],
        };
        Body::Parts(parts)
    }
}

fn listed(files: &[File], cx: &mut Context<Board<Pdf>>) -> AnyElement {
    if files.is_empty() {
        let none = cx.text("copilot.pdf.none");
        return empty("picture_as_pdf", none, None, cx).into_any_element();
    }
    let rows = files.iter().map(|file| {
        let to = Route::of(["copilot", "pdf", &file.id]);
        let when = quiet(cx.clock().short(file.modified_at as i64), cx);
        let when = vec![when.into_any_element()];
        let icon = Some(front("picture_as_pdf", cx));
        div()
            .id(SharedString::from(&file.id))
            .relative()
            .w_full()
            .cursor_pointer()
            .child(line(icon, &file.name, [], when, cx))
            .on_click(move |_, window, cx| open(to.clone(), window, cx))
            .named(format!("pdf {}", file.name))
            .into_any_element()
    });
    lines(rows.collect(), cx).into_any_element()
}

fn asked(board: &Board<Pdf>, cx: &mut Context<Board<Pdf>>) -> AnyElement {
    let sheet = &board.sheet;
    let does = |what| board.busy && sheet.does == what;
    let field = Textarea::new(&sheet.question)
        .aria_label(cx.text("copilot.drivePdf.questionLabel"))
        .off(board.busy, cx);
    let send = press_first("ask-pdf", "copilot.drivePdf.askSubmit", cx)
        .loading(does("ask"))
        .disabled(board.busy)
        .on_click(cx.listener(|board, _, window, cx| ask(board, false, window, cx)));
    let whole = press("summarize-pdf", "copilot.drivePdf.summarize", cx)
        .loading(does("summarize"))
        .disabled(board.busy)
        .on_click(cx.listener(|board, _, window, cx| ask(board, true, window, cx)));
    let reads = does("ask") || does("summarize");
    let reads = reads.then(|| quiet(cx.text("copilot.drivePdf.asking"), cx));
    let answer = sheet.answer.as_ref().map(|answer| {
        let from = answer.citations.iter();
        let from = from.map(|one| (one.page, one.excerpt.as_str()));
        let notices = answer.notices.iter().flatten();
        let notices = notices.map(|notice| quiet(notice, cx));
        card(cx)
            .relative()
            .p(px(14.))
            .gap(px(12.))
            .child(markdown("pdf-answer", answer.answer.clone(), cx))
            .children(pages(from, cx))
            .children(notices)
            .named("pdf-answer")
    });
    block(cx.text("copilot.drivePdf.askTab"), None, vec![], cx)
        .child(div().relative().w_full().child(field).named("question"))
        .child(row().gap(px(8.)).child(send).child(whole))
        .children(reads)
        .children(answer)
        .into_any_element()
}

fn spoken(board: &Board<Pdf>, cx: &mut Context<Board<Pdf>>) -> AnyElement {
    let sheet = &board.sheet;
    let speaks = board.busy && sheet.does == "spoken";
    let view = cx.entity();
    let keeps = tick(
        "keep-speech",
        cx.text("copilot.drivePdf.saveAudio"),
        sheet.keeps,
        board.busy,
        move |on, _, cx| {
            view.update(cx, |board, cx| {
                board.sheet.keeps = on;
                cx.notify();
            });
        },
    );
    let make = press("speak-pdf", "copilot.drivePdf.spokenCreate", cx)
        .loading(speaks)
        .disabled(board.busy)
        .on_click(cx.listener(|board, _, window, cx| speak(board, window, cx)));
    let speaks = speaks.then(|| quiet(cx.text("copilot.drivePdf.speaking"), cx));
    let spoken = sheet.spoken.as_ref().map(|(spoken, player)| {
        let from = spoken.citations.iter();
        let from = from.map(|one| (one.page, one.excerpt.as_str()));
        let file = spoken.saved_file.as_ref().map(|file| {
            let to = Route::of(["drive", "preview", &file.id]);
            let button = press("open-speech", "copilot.pdf.openSpeech", cx)
                .on_click(move |_, window, cx| open(to.clone(), window, cx));
            row().child(button)
        });
        card(cx)
            .relative()
            .p(px(14.))
            .gap(px(12.))
            .child(player.clone())
            .child(markdown("pdf-spoken", spoken.summary.clone(), cx))
            .children(file)
            .children(pages(from, cx))
            .named("pdf-spoken")
    });
    let lead = Some(cx.text("copilot.drivePdf.spokenIntro"));
    block(cx.text("copilot.drivePdf.spokenTab"), lead, vec![], cx)
        .child(keeps)
        .child(row().child(make))
        .children(speaks)
        .children(spoken)
        .into_any_element()
}
