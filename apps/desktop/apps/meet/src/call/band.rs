//! What is said, over the foot of the stage: as it was spoken, or in the language the person reads, with the words that
//! were spoken one press away.

use super::{
    room::translated::name_of,
    stage::{Stage, badge},
};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use ows_calls::contract::Caption;
use ows_ui::{
    Named, Words,
    palette::Paint,
    parts::{column, row, symbol},
    people,
};

impl Stage {
    pub(super) fn captions(&self, paint: &Paint, cx: &mut Context<Self>) -> Option<Div> {
        let room = self.room.read(cx);
        let lines: Vec<_> = room.captions.lines().cloned().collect();
        let known = room.translation.as_ref();
        let hears = known.is_some_and(|it| it.interpretation);
        let language = known.and_then(|it| it.language.clone());
        if !(room.captions_on && !lines.is_empty() || hears) {
            return None;
        }
        let language = language.map(|tag| {
            let given = [("language", name_of(&tag).into())];
            let text = cx.text_with("meet.translation.activeChip", &given);
            Self::state("language", text)
        });
        let hears = hears.then(|| {
            Self::state("volume_up", cx.text("meet.translation.machineBadge")).named("interpreted")
        });
        let head = (language.is_some() || hears.is_some()).then(|| {
            row()
                .flex_wrap()
                .gap(px(8.))
                .children(language.map(|chip| chip.named("caption-language-now")))
                .children(hears)
        });
        let from = lines.len().saturating_sub(3);
        let lines = lines[from..].iter();
        let lines: Vec<_> = lines.map(|line| self.line(line, paint, cx)).collect();
        Some(
            row()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(12.))
                .justify_center()
                .child(
                    column()
                        .w_full()
                        .max_w(px(616.))
                        .mx(px(16.))
                        .p(px(12.))
                        .gap(px(8.))
                        .rounded(px(16.))
                        .bg(gpui::black().opacity(0.72))
                        .text_color(gpui::white())
                        .children(head)
                        .children(lines)
                        .named("captions"),
                ),
        )
    }

    fn state(icon: &str, text: SharedString) -> Div {
        row()
            .relative()
            .h(px(24.))
            .px(px(8.))
            .gap(px(4.))
            .rounded(px(12.))
            .bg(gpui::white().opacity(0.16))
            .text_size(px(12.))
            .child(symbol(icon).size(px(14.)))
            .child(text)
    }

    fn line(&self, line: &Caption, paint: &Paint, cx: &mut Context<Self>) -> AnyElement {
        let room = self.room.read(cx);
        let person = room.people().find(|person| person.id == line.participant);
        let name = person.map_or_else(
            || cx.text("meet.captions.unknown"),
            |person| Self::name(room, person, cx),
        );
        let face = person.map(|person| {
            let user = &person.user;
            people::person(&user.id, user.name.clone(), user.picture.clone(), 40., cx)
        });
        let said = line.translation.as_ref().map_or(&line.text, |it| &it.text);
        let shows = self.originals.contains(&line.id);
        let original = line.translation.is_some().then(|| {
            let id = line.id.clone();
            let text = cx.text(if shows {
                "meet.translation.hideOriginal"
            } else {
                "meet.translation.showOriginal"
            });
            let press = div()
                .id(SharedString::from(format!("original {id}")))
                .role(Role::Button)
                .relative()
                .cursor_pointer()
                .text_size(px(12.))
                .text_color(gpui::white().opacity(0.8))
                .hover(|it| it.underline())
                .child(text)
                .on_click(cx.listener(move |stage, _, _, cx| {
                    if !stage.originals.remove(&id) {
                        stage.originals.insert(id.clone());
                    }
                    cx.notify();
                }))
                .named("caption-original");
            let spoken = shows.then(|| {
                div()
                    .text_size(px(14.))
                    .text_color(gpui::white().opacity(0.8))
                    .child(line.text.clone())
            });
            column()
                .gap(px(2.))
                .child(row().child(press))
                .children(spoken)
        });
        row()
            .items_start()
            .gap(px(12.))
            .children(face)
            .child(
                column()
                    .min_w_0()
                    .child(
                        row()
                            .gap(px(6.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(name)
                            .when(line.by_agent, |name| {
                                name.child(badge(cx.text("meet.agent.mark"), paint))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(16.))
                            .line_height(px(22.))
                            .child(said.clone()),
                    )
                    .children(original),
            )
            .into_any_element()
    }
}
