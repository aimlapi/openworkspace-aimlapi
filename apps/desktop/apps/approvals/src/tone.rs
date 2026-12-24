//! The colors of the categories, and the controls that are the same on every page here.

use gpui::{App, Div, FontWeight, Hsla, SharedString, Window, div, prelude::*, px};
use gpui_component::{
    button::ButtonVariants,
    menu::{DropdownMenu, PopupMenuItem},
    scroll::ScrollableElement,
};
use ows_ui::{
    Named, Paints, When,
    look::hsla,
    palette::AVATARS,
    parts::{row, small_button, symbol},
    pieces::{ground, soft_tile},
};
use std::rc::Rc;

use crate::chooser::category_symbol;

/// A category's color goes with its icon, so that a kind of request is known before its name is read.
fn category_color(icon: &str) -> Hsla {
    let at = match icon {
        "money" => 2,
        "cart" => 3,
        "people" => 6,
        "shield" => 4,
        "office" => 5,
        "travel" | "project" => 0,
        _ => 7,
    };
    hsla(AVATARS[at])
}
pub fn category_tile(icon: &str, size: f32, cx: &App) -> Div {
    soft_tile(category_symbol(icon), category_color(icon), size, cx)
}

/// Until when something is wanted. What is late says so by its color.
pub fn due(at: i64, short: bool, cx: &App) -> Div {
    let paint = cx.paint();
    let late = at < cx.clock().now().timestamp().as_millisecond();
    let words = if short {
        cx.clock().date(at)
    } else {
        cx.clock().long(at)
    };
    row()
        .gap(px(4.))
        .min_w_0()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(if late {
            paint.error
        } else {
            paint.on_surface_variant
        })
        .child(symbol("schedule").size(px(16.)))
        .child(div().min_w_0().truncate().child(ows_ui::cut::cut(words)))
}

/// A page of cards that scrolls on its ground, with its content in the middle.
pub fn cards(name: &'static str, content: Div, cx: &App) -> Div {
    // Under the last line stays room, so that a message in the corner never lies over its buttons.
    let content = content.pb(px(72.));
    ground(cx).child(
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(div().size_full().overflow_y_scrollbar().child(content))
            .named(name),
    )
}
/// What a group of cards is.
pub fn group_title(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(15.))
        .line_height(px(22.))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}
/// How many cards stand beside each other in a window of this width.
pub fn beside(window: &Window) -> u16 {
    let width = f32::from(window.viewport_size().width);
    ((width - 380.) / 320.).clamp(1., 3.) as u16
}

/// One of the choices in a toolbar: what it is about while everything is shown, and what was chosen of it. The menu's
/// lines have the names `pick::choice_button` gives them.
pub fn narrow_by<T: Clone + PartialEq + 'static>(
    id: &'static str,
    about: SharedString,
    value: &Option<T>,
    all: SharedString,
    choices: Vec<(T, SharedString)>,
    chosen: impl Fn(Option<T>, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let paint = cx.paint();
    let now = choices.iter().find(|(one, _)| Some(one) == value.as_ref());
    let label = now.map_or(about.clone(), |(_, name)| name.clone());
    let lines: Vec<_> = std::iter::once((None, all))
        .chain(choices.into_iter().map(|(one, name)| (Some(one), name)))
        .map(|(one, name)| (one == *value, one, name))
        .collect();
    let chosen = Rc::new(chosen);
    let button = small_button(id)
        .label(label.clone())
        .dropdown_caret(true)
        .tooltip(about)
        .when(value.is_some(), |button| {
            button
                .ghost()
                .bg(paint.primary_container)
                .text_color(paint.on_primary_container)
        });
    div()
        .relative()
        .flex_none()
        .named(id)
        .child(button.dropdown_menu(move |menu, _, _| {
            let menu = menu.scrollable(true).max_h(px(320.));
            lines.iter().fold(menu, |menu, (on, one, name)| {
                let (chosen, one, shown) = (chosen.clone(), one.clone(), name.clone());
                let named = format!("choose {name}");
                menu.item(
                    PopupMenuItem::element(move |_, _| {
                        div().relative().child(shown.clone()).named(named.clone())
                    })
                    .accessibility_label(name.clone())
                    .checked(*on)
                    .on_click(move |_, window, cx| chosen(one.clone(), window, cx)),
                )
            })
        }))
}
