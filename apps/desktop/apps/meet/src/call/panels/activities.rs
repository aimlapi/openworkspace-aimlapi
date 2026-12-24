//! What the people in a call do together: polls, questions, breakout rooms and quizzes.

use super::{super::Room, polls::Polls, questions::Questions, rooms::Rooms};
use crate::page::parts::tab;
use gpui::{
    AnyView, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    prelude::*, px,
};
use ows_ui::{
    Paints, Words,
    parts::{column, row, symbol},
};

const TABS: [(&str, &str); 4] = [
    ("polls", "bar_chart"),
    ("qa", "help"),
    ("breakout", "grid_view"),
    ("quizzes", "checklist"),
];

pub struct Activities {
    open: usize,
    tabs: [AnyView; 4],
}

impl Activities {
    pub fn new(room: Entity<Room>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let polls = cx.new(|cx| Polls::new(room.clone(), false, window, cx));
        let quizzes = cx.new(|cx| Polls::new(room.clone(), true, window, cx));
        // Where the meeting is split into rooms, they are what one comes for.
        let open = if room.read(cx).rooms.are_open() { 2 } else { 0 };
        let rooms = cx.new(|cx| Rooms::new(room.clone(), window, cx));
        let questions = cx.new(|cx| Questions::new(room, window, cx));
        Self {
            open,
            tabs: [polls.into(), questions.into(), rooms.into(), quizzes.into()],
        }
    }
}

impl Render for Activities {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.paint().outline_variant;
        let tabs = TABS.iter().enumerate().map(|(at, (name, icon))| {
            let text = cx.text(&format!("meet.interaction.tab.{name}"));
            tab(name, "", self.open == at, cx)
                .flex_1()
                .justify_center()
                .gap(px(4.))
                .px(px(4.))
                .child(symbol(icon).size(px(16.)))
                .child(text)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open = at;
                    cx.notify();
                }))
        });
        let tabs: Vec<_> = tabs.collect();
        column()
            .gap(px(16.))
            .child(
                row()
                    .text_size(px(13.))
                    .border_b_1()
                    .border_color(line)
                    .children(tabs),
            )
            .child(self.tabs[self.open].clone())
    }
}
