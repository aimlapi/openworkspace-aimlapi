//! A message that is set as a whole: a title on a tinted ground, a lead, points, and what it leads to. It has the
//! measures of the page's (`modules/chat/client/rich-post.css`).

use crate::{
    resource,
    rich::blocks,
    text::{Block, Inline, Mark},
    wire::Presentation,
};
use gpui::{
    AnyElement, App, ClickEvent, FontWeight, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px,
};
use ows_api::chat::message_get::Card;
use ows_ui::{
    Named, Paints, Words,
    parts::{Parts, column, quiet, row, symbol},
};
use std::rc::Rc;

/// What a click on a link of it does.
type Opens = Rc<dyn Fn(&Card, &mut Window, &mut App)>;

impl Presentation {
    /// Whether it says all that the message says, with every link in its order. Else the text is shown.
    pub fn matches(&self, text: &str, cards: &[Card]) -> bool {
        let points = self.points.iter();
        let points = points.map(|point| format!("- {} \u{b7} {}", point.label, point.detail));
        let mut lines = vec![self.title.clone(), self.lead.clone()];
        lines.extend(points);
        for card in cards {
            let Some(url) = &card.url else { return false };
            lines.push(url.clone());
        }
        lines.join("\n") == text
    }

    pub fn draw(
        &self,
        id: &str,
        cards: &[Card],
        opens: impl Fn(&Card, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let paint = cx.paint();
        let opens: Opens = Rc::new(opens);
        // What the person may not see is a count, and no card of its own.
        let shown: Vec<_> = cards
            .iter()
            .filter(|card| card.state != "restricted")
            .collect();
        let shut = cards.len() - shown.len();
        let pictured = |card: &&&Card| {
            let draft = card.reader.as_ref().is_some_and(|by| by.role == "viewer")
                && card
                    .details
                    .as_ref()
                    .is_some_and(|it| it["published"] == false);
            card.state == "ok" && card.url.is_some() && card.cover.is_some() && !draft
        };
        let pictures: Vec<_> = shown.iter().filter(pictured).copied().collect();
        let of_kind = |kind: &'static str| {
            move |card: &&Card| card.state == "ok" && card.kind.as_deref() == Some(kind)
        };
        // A site with its form is one invitation.
        let invites = shown.len() == 2 && shown.iter().copied().any(|card| of_kind("form")(&card));
        let site = pictures.iter().copied().find(of_kind("site"));
        let front = site
            .filter(|_| invites)
            .or_else(|| (pictures.len() == 1).then(|| pictures[0]));
        let gallery = front.is_none() && pictures.len() > 1;

        let cover = front.and_then(|card| {
            let cover = resource::cover(card, window, cx)?;
            let (opened, opens) = (card.clone(), opens.clone());
            Some(
                div()
                    .id(SharedString::from(format!("{id} cover")))
                    .h(px(162.))
                    .mb(px(12.))
                    .rounded(px(8.))
                    .bg(paint.surface_container)
                    .overflow_hidden()
                    .cursor_pointer()
                    .on_click(move |_, window, cx| opens(&opened, window, cx))
                    .child(cover),
            )
        });
        let points = self.points.iter().map(|point| {
            let label = Inline::Text(point.label.clone());
            let label = Inline::Marked(Mark::Bold, vec![label]);
            vec![label, Inline::Text(format!(" {}", point.detail))]
        });
        let points = Block::List {
            ordered: false,
            items: points.collect(),
        };
        let lead = Block::Paragraph(vec![Inline::Text(self.lead.clone())]);
        let links = shown.iter().map(|card| {
            let id = SharedString::from(format!("{id} {}", card.r#ref.id));
            if card.state != "ok" || card.url.is_none() {
                return resource::shut(card, id, None, cx);
            }
            let (opened, opens) = ((*card).clone(), opens.clone());
            let press = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                opens(&opened, window, cx);
            };
            if gallery {
                asset(card, id, shown.len() > 3, press, window, cx)
            } else {
                let first = invites && of_kind("form")(card);
                action(card, id, first, press, cx)
            }
        });
        let links: Parts = links.collect();
        let restricted = (shut > 0).then(|| {
            let words = quiet(
                cx.text_with("chat.post.restricted", &[("count", shut.into())]),
                cx,
            );
            row()
                .relative()
                .w_full()
                .gap(px(6.))
                .child(symbol("lock").size(px(16.)))
                .child(words)
                .named("restricted")
        });
        let links = (!links.is_empty() || restricted.is_some()).then(|| {
            row()
                .flex_wrap()
                .items_stretch()
                .gap(px(8.))
                .mt(px(12.))
                .pt(px(12.))
                .border_t_1()
                .border_color(paint.outline_variant)
                .children(links)
                .children(restricted)
        });
        column()
            .w(px(520.))
            .max_w_full()
            .rounded(px(12.))
            .border_1()
            .border_color(paint.outline_variant)
            .bg(paint.surface)
            .overflow_hidden()
            .child(
                div()
                    .px(px(16.))
                    .py(px(12.))
                    .bg(paint.primary_container)
                    .text_color(paint.on_primary_container)
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .child(
                column()
                    .px(px(16.))
                    .pt(px(14.))
                    .pb(px(16.))
                    .children(cover)
                    .child(blocks(id, &[lead, points], &[], window, cx))
                    .children(links),
            )
            .into_any_element()
    }
}

/// A thing the message leads to, as a button with its name.
fn action(
    card: &Card,
    id: SharedString,
    first: bool,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let paint = cx.paint();
    let name = card.name.clone().unwrap_or_default();
    row()
        .id(id)
        .role(gpui::Role::Button)
        .aria_label(name.clone())
        .tab_index(0)
        .relative()
        .flex_grow(1.)
        .flex_basis(px(184.))
        .min_h(px(32.))
        .px(px(12.))
        .gap(px(6.))
        .justify_center()
        .rounded(px(6.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .map(|button| match first {
            true => button
                .bg(paint.primary_container)
                .text_color(paint.on_primary_container),
            false => button.border_1().border_color(paint.soft_line()),
        })
        .hover(|button| button.bg(paint.state_hover))
        .on_click(press)
        .child(div().min_w_0().child(name.clone()))
        .child(symbol("open_in_new").size(px(14.)).flex_none())
        .named(format!("link {name}"))
        .into_any_element()
}

/// One of several things with pictures: beside each other as long as they are few, else a line for each.
fn asset(
    card: &Card,
    id: SharedString,
    lines: bool,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let paint = cx.paint();
    let name = card.name.clone().unwrap_or_default();
    let cover = resource::cover(card, window, cx);
    let icon = resource::icon(card, 18., cx);
    let preview = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(paint.surface_container)
        .overflow_hidden()
        .children(cover);
    let label = row()
        .flex_1()
        .min_w_0()
        .p(px(8.))
        .gap(px(6.))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(ows_ui::cut::cut(name.clone())),
        )
        .child(symbol("open_in_new").size(px(14.)).flex_none());
    let frame = div().id(id).relative().flex().overflow_hidden();
    let frame = if lines {
        let preview = preview.w(px(80.)).h(px(45.)).items_start();
        frame.w_full().flex_row().child(preview).child(label)
    } else {
        let preview = preview.w_full().h(px(90.)).items_start();
        frame
            .flex_1()
            .min_w(px(140.))
            .flex_col()
            .child(preview)
            .child(label)
    };
    frame
        .rounded(px(8.))
        .border_1()
        .border_color(paint.outline_variant)
        .cursor_pointer()
        .hover(|card| card.border_color(paint.outline).bg(paint.state_hover))
        .on_click(press)
        .named(format!("link {name}"))
        .into_any_element()
}
