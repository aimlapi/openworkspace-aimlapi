//! A button that shows what is chosen and offers the rest, for the calendar's forms.

use gpui::{AnyElement, App, IntoElement, SharedString, Styled, Window, div, prelude::*, px};
use gpui_component::{
    Disableable, StyledExt,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};
use ows_ui::{Named, parts::small_button};

pub fn choice<T: Clone + PartialEq + 'static>(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    options: Vec<(T, SharedString)>,
    chosen: &T,
    enabled: bool,
    choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let as_it_is = |button| button;
    offered(
        id.into(),
        label.into(),
        options,
        chosen,
        enabled,
        choose,
        as_it_is,
    )
}
/// The same among the fields of a dialog, as high as they are.
pub fn select<T: Clone + PartialEq + 'static>(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    options: Vec<(T, SharedString)>,
    chosen: &T,
    enabled: bool,
    choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let drawn = |button: Button| {
        button
            .h(px(36.))
            .px(px(12.))
            .text_size(px(14.))
            .font_normal()
    };
    offered(
        id.into(),
        label.into(),
        options,
        chosen,
        enabled,
        choose,
        drawn,
    )
}
/// The same with a button that is `drawn` in its own way.
pub fn offered<T: Clone + PartialEq + 'static>(
    id: SharedString,
    label: SharedString,
    options: Vec<(T, SharedString)>,
    chosen: &T,
    enabled: bool,
    choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
    drawn: impl FnOnce(Button) -> Button,
) -> AnyElement {
    let shown = options
        .iter()
        .find(|(value, _)| value == chosen)
        .map_or_else(SharedString::default, |(_, text)| text.clone());
    let chosen = chosen.clone();
    div()
        .relative()
        .max_w_full()
        .named(id.clone())
        .child(
            drawn(small_button(id.clone()))
                .label(shown)
                .accessibility_label(label)
                .dropdown_caret(true)
                .disabled(!enabled)
                .dropdown_menu(move |menu, _, _| {
                    let menu = menu.scrollable(true).max_h(px(320.));
                    options.iter().fold(menu, |menu, (value, text)| {
                        let (choose, value) = (choose.clone(), value.clone());
                        let (shown, read) = (text.clone(), text.clone());
                        let name = format!("{id} {text}");
                        menu.item(
                            PopupMenuItem::element(move |_, _| {
                                div().relative().child(shown.clone()).named(name.clone())
                            })
                            .accessibility_label(read)
                            .checked(value == chosen)
                            .on_click(move |_, window, cx| choose(value.clone(), window, cx)),
                        )
                    })
                }),
        )
        .into_any_element()
}
