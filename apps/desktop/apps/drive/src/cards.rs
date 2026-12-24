//! Files as cards: a picture of what is in each, its name, and when one had to do with it. A folder is a low card with
//! its name alone.

use crate::{Drive, cover, file::File, place::Place};
use gpui::{
    Context, Div, FontWeight, IntoElement, Role, SharedString, Stateful, Window, div, prelude::*,
    px,
};
use ows_ui::{
    Named, Paints,
    parts::{column, lifted, quiet, row},
    picture::picture,
};

/// The picture over a card's name.
const COVER: f32 = 124.;

impl Drive {
    /// The frame of a card: white on the ground, lifted under the pointer, tinted while it is chosen.
    fn card(&self, file: &File, cx: &Context<Self>) -> Stateful<Div> {
        let paint = cx.paint();
        let chosen = self.choice.has(&file.id);
        let at = self.choice.at.as_deref() == Some(&file.id);
        div()
            .id(SharedString::from(file.id.clone()))
            .role(Role::ListItem)
            .w_full()
            .overflow_hidden()
            .rounded(px(8.))
            .border_1()
            .border_color(if at || chosen {
                paint.primary
            } else {
                paint.card_outline
            })
            .map(|card| {
                if chosen {
                    card.bg(paint.primary_container)
                        .text_color(paint.on_primary_container)
                } else {
                    card.bg(paint.card)
                        .hover(|card| card.bg(paint.card_hover).shadow(lifted()))
                }
            })
    }

    pub(crate) fn draw_folder(
        &self,
        file: &File,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let card = self.card(file, cx).child(
            row()
                .h(px(46.))
                .pl(px(12.))
                .pr(px(8.))
                .gap(px(10.))
                .child(file.mark(20., cx))
                .child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(ows_ui::cut::cut(file.name.clone())),
                        )
                        .children(self.signs(file, cx).into_iter().take(2)),
                )
                .child(self.more_button(file, cx)),
        );
        self.active(card, file, cx)
            .named(format!("file {}", file.name))
    }

    pub(crate) fn draw_card(
        &self,
        file: &File,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let paint = cx.paint();
        let picture = file.cover().and_then(|path| picture(&path, window, cx));
        // What overflows is cut off straight: the picture has the round corners itself.
        let inside = match picture {
            Some(picture) => div().size_full().rounded_t(px(7.)).bg(gpui::white()).child(
                picture
                    .size_full()
                    .rounded_t(px(7.))
                    .object_fit(gpui::ObjectFit::Cover),
            ),
            None => cover::drawn(
                file.type_of(),
                &file.name,
                file.preview.as_deref(),
                file.icon(cx),
                cx,
            )
            .rounded_t(px(7.)),
        };
        let when = if self.place == Place::Home {
            "reason"
        } else {
            "modified"
        };
        let card = self.card(file, cx).child(
            column()
                .child(
                    div()
                        .w_full()
                        .h(px(COVER))
                        .overflow_hidden()
                        .border_b_1()
                        .border_color(paint.divider_soft)
                        .child(inside),
                )
                .child(
                    row()
                        .h(px(62.))
                        .pl(px(12.))
                        .pr(px(8.))
                        .gap(px(10.))
                        .child(file.mark(20., cx))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(ows_ui::cut::cut(file.name.clone())),
                                )
                                .child(
                                    row()
                                        .gap(px(6.))
                                        .child(
                                            quiet(self.cell(when, file, cx), cx)
                                                .min_w_0()
                                                .truncate(),
                                        )
                                        .children(self.signs(file, cx).into_iter().take(2)),
                                ),
                        )
                        .child(self.more_button(file, cx)),
                ),
        );
        self.active(card, file, cx)
            .named(format!("file {}", file.name))
    }
}
