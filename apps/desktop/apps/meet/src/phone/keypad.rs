//! The twelve keys of a telephone, for a number and in a call. Their measures are the page's
//! (`modules/meet/client/phone.css`).

use crate::call::look::filled;
use gpui::{Div, FontWeight, SharedString, Window, div, prelude::*, px};
use gpui_component::button::Button;
use ows_ui::{
    Named, Words,
    palette::Paint,
    parts::{button, column, row},
};

const KEYS: [(char, &str); 12] = [
    ('1', ""),
    ('2', "ABC"),
    ('3', "DEF"),
    ('4', "GHI"),
    ('5', "JKL"),
    ('6', "MNO"),
    ('7', "PQRS"),
    ('8', "TUV"),
    ('9', "WXYZ"),
    ('*', ""),
    ('0', "+"),
    ('#', ""),
];

/// How large the keys are, and what is between two columns and two rows: less in a window that is low.
#[derive(Clone, Copy)]
pub struct Measure {
    pub key: f32,
    pub column: f32,
    pub row: f32,
}
/// A window this low has to hold everything in less, as the page has it.
pub const LOW: f32 = 760.;
impl Measure {
    pub fn of(window: &Window) -> Self {
        let height = f32::from(window.viewport_size().height);
        let within = |share: f32, least: f32, most: f32| (height * share).clamp(least, most);
        if height <= LOW {
            return Self {
                key: (0.15 * height - 40.).clamp(48., 70.),
                column: within(0.03, 17., 28.),
                row: 9.,
            };
        }
        Self {
            key: within(0.089, 52., 76.),
            column: within(0.03, 17., 28.),
            row: within(0.016, 7., 16.),
        }
    }
    pub fn width(self) -> f32 {
        3. * self.key + 2. * self.column
    }
}

/// The keys on a ground of `paint`. `dress` gives each its events: what a key does is the caller's.
pub fn keys(
    measure: Measure,
    paint: &Paint,
    plus: bool,
    dress: impl Fn(char, Button) -> Button,
    cx: &gpui::App,
) -> Div {
    let key = |(sign, letters): (char, &'static str)| {
        let large = measure.key * if sign == '*' { 0.5 } else { 0.4 };
        // A star stands high in most typefaces, and in the middle of a key as this sign.
        let shown = if sign == '*' {
            "\u{2217}".into()
        } else {
            sign.to_string()
        };
        let letters = letters.replace('+', if plus { "+" } else { "" });
        let button = button(SharedString::from(format!("key {sign}")));
        let button = filled(button, paint.surface_container_high, paint.on_surface, cx)
            .size(px(measure.key))
            .rounded_full()
            .accessibility_label(sign.to_string())
            .child(
                column()
                    .items_center()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_size(px(large))
                            .line_height(px(measure.key * 0.44))
                            .child(shown),
                    )
                    .when(sign != '*' && sign != '#', |face| {
                        face.child(
                            div()
                                .h(px(12.))
                                .text_size(px(10.))
                                .line_height(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(paint.on_surface_variant)
                                .child(letters),
                        )
                    }),
            );
        let button = if sign == '0' && plus {
            button.tooltip(cx.text("meet.phone.plus"))
        } else {
            button
        };
        div()
            .relative()
            .child(dress(sign, button))
            .named(format!("key {sign}"))
    };
    let rows = KEYS.chunks(3).map(|keys| {
        row()
            .gap(px(measure.column))
            .children(keys.iter().map(|it| key(*it)))
    });
    column().gap(px(measure.row)).children(rows)
}
