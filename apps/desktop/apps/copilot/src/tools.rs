//! The assistant's tools beside the conversation, and what several of them draw.

use crate::set_up::administers;
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px,
};
use ows_ui::{
    Named, Route, Words, Workspace,
    board::{Board, Body, Reading, Sheet},
    cards::{Tone, front, line, lines, state},
    open,
    parts::{column, quiet, row},
};

/// Each with its icon and what says what it is for.
const TOOLS: [(&str, &str, &str); 10] = [
    ("notebooks", "menu_book", "copilot.notebooks.empty"),
    ("gems", "psychology", "copilot.bp29.gems.subtitle"),
    ("research", "description", "copilot.bp29.research.subtitle"),
    ("briefing", "schedule", "copilot.bp29.briefing.subtitle"),
    ("images", "image", "copilot.bp29.images.subtitle"),
    ("decks", "slideshow", "copilot.bp29.decks.subtitle"),
    ("pdf", "picture_as_pdf", "copilot.pdf.lead"),
    ("organize", "drive_file_move", "copilot.organize.lead"),
    ("mailbox", "mail", "copilot.mailbox.lead"),
    ("setup", "settings", "copilot.setup.help.intro"),
];

pub struct Tools;

impl Sheet for Tools {
    type Read = ();

    fn read(&self, _: &Route, _: &App) -> Reading<()> {
        ows_ui::board::nothing()
    }
    fn title(&self, _: Option<&()>, cx: &App) -> SharedString {
        cx.text("copilot.own.tools")
    }

    fn draw(_: &Board<Self>, _: &(), _: &mut Window, cx: &mut Context<Board<Self>>) -> Body {
        let is_offered = |name: &str| match name {
            "mailbox" => Workspace::of(cx).has("mail"),
            "setup" => administers(cx),
            _ => true,
        };
        let tools = TOOLS.iter().filter(|(name, ..)| is_offered(name));
        let rows = tools.map(|&(name, icon, lead)| {
            let title = match name {
                "notebooks" => cx.text("copilot.notebooks.title"),
                "pdf" => cx.text("copilot.drivePdf.askTitle"),
                "organize" => cx.text("copilot.driveOrganize.title"),
                "mailbox" => cx.text("copilot.mail.history"),
                "setup" => cx.text("copilot.setup.help.open"),
                name => cx.text(&format!("copilot.bp29.mode.{name}")),
            };
            let icon = Some(front(icon, cx));
            div()
                .id(name)
                .relative()
                .w_full()
                .cursor_pointer()
                .child(line(icon, title, [cx.text(lead)], vec![], cx))
                .on_click(move |_, window, cx| open(Route::of(["copilot", name]), window, cx))
                .named(format!("tool {name}"))
                .into_any_element()
        });
        Body::Parts(vec![lines(rows.collect(), cx).into_any_element()])
    }
}

/// Where a part of an answer is from: its title, its source, its words, and whether they looked like instructions.
pub fn cited(
    all: impl Iterator<Item = (String, String, String, bool)>,
    cx: &App,
) -> Option<AnyElement> {
    let rows = all
        .enumerate()
        .map(|(at, (title, source, excerpt, flagged))| {
            let flagged = flagged.then(|| {
                let text = cx.text("copilot.bp29.research.flaggedExternal");
                state(text, Tone::Look, cx)
            });
            row()
                .items_start()
                .gap(px(8.))
                .child(quiet(format!("[{}]", at + 1), cx).flex_none())
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(format!("{title} \u{00b7} {source}")))
                        .child(quiet(excerpt, cx).line_clamp(2).text_ellipsis()),
                )
                .children(flagged)
        });
    let rows: Vec<_> = rows.collect();
    if rows.is_empty() {
        return None;
    }
    let title = quiet(cx.text("copilot.bp29.research.citations"), cx);
    let sources = column().gap(px(8.)).child(title).children(rows);
    Some(sources.into_any_element())
}
