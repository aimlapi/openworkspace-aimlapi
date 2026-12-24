//! Fields for the event's form that stay behind what they hold: a light ground without a line says where something can
//! be written, and a frame is around the one that is written in.

use gpui::{
    AnyElement, App, Div, Entity, FocusHandle, Focusable, Hsla, MouseButton, Pixels, SharedString,
    Stateful, Window, div, prelude::*, px,
};
use gpui_component::{
    Sizable, StyledExt,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    date_picker::{DatePicker, DatePickerState},
    input::{Input, InputState},
    time_field::{TimeField, TimeFieldState},
};
use ows_ui::{
    Named, Paints,
    parts::{row, small_button, symbol},
    pick::People,
};

/// How far such a field stands out to the left, so that its words begin where the words over it do.
pub const OUT: f32 = 8.;

/// How wide a word is in a field, for one that is no wider than what it shows.
pub fn wide(text: &SharedString, window: &Window) -> Pixels {
    let run = window.text_style().to_run(text.len());
    let line = window
        .text_system()
        .shape_line(text.clone(), px(14.), &[run], None);
    line.width
}

/// The place of a field.
pub fn place(id: &'static str, writes: bool, cx: &App) -> Stateful<Div> {
    let paint = cx.paint();
    row()
        .id(id)
        .relative()
        .rounded(px(6.))
        .border_1()
        .map(|field| {
            if writes {
                field.border_color(paint.focus_ring)
            } else {
                field
                    .border_color(gpui::transparent_black())
                    .bg(paint.surface_container)
                    .hover(|field| field.bg(paint.surface_container_high))
            }
        })
}

/// A line of text.
pub fn text(id: &'static str, state: &Entity<InputState>, window: &Window, cx: &App) -> Div {
    let writes = state.focus_handle(cx).is_focused(window);
    let field = Input::new(state)
        .appearance(false)
        .h(px(26.))
        .px(px(OUT - 1.))
        .py_0()
        .text_size(px(14.));
    div()
        .relative()
        .ml(px(-OUT))
        .child(place(id, writes, cx).h(px(28.)).child(field))
        .named(id)
}

/// The title of what is made or changed: the largest words of the form, over a line of their own that is as wide as the
/// fields under it.
pub fn title(id: &'static str, state: &Entity<InputState>, window: &Window, cx: &App) -> Div {
    let paint = cx.paint();
    let writes = state.focus_handle(cx).is_focused(window);
    let field = Input::new(state)
        .appearance(false)
        .h(px(32.))
        .px(px(OUT))
        .py_0()
        .text_size(px(20.))
        .line_height(px(28.))
        // What it asks for is no title yet.
        .when(!state.read(cx).value().is_empty(), |field| {
            field.font_bold()
        });
    div()
        .relative()
        .ml(px(-OUT))
        .pb(px(4.))
        .border_b_1()
        .border_color(if writes {
            paint.primary
        } else {
            paint.outline_variant
        })
        .child(field)
        .named(id)
}

/// A date, with the days to choose from under it.
pub fn date(
    id: &'static str,
    state: &Entity<DatePickerState>,
    label: SharedString,
    window: &Window,
    cx: &App,
) -> Div {
    let writes = state.focus_handle(cx).contains_focused(window, cx);
    let picker = DatePicker::new(state)
        .appearance(false)
        .small()
        .cleanable(false)
        .accessibility_label(label)
        .text_size(px(14.));
    let field = place(id, writes, cx).h(px(28.)).w(px(148.)).child(picker);
    div().relative().flex_none().child(field).named(id)
}

/// A time of the day.
pub fn time(id: &'static str, state: &Entity<TimeFieldState>, window: &Window, cx: &App) -> Div {
    let paint = cx.paint();
    let writes = state.focus_handle(cx).is_focused(window);
    let clear = gpui::transparent_black();
    let field = TimeField::new(state)
        .small()
        .text_size(px(14.))
        .rounded(px(6.))
        .when(!writes, |field| field.bg(clear).border_color(clear));
    div()
        .relative()
        .flex_none()
        .rounded(px(6.))
        .bg(paint.surface_container)
        .hover(|field| field.bg(paint.surface_container_high))
        .child(field)
        .named(id)
}

/// The colors of the ground that a field for people lies on.
#[derive(Clone, Copy)]
pub struct Ground {
    pub ground: Hsla,
    /// The field's own, while nobody writes in it.
    pub rest: Hsla,
    pub ink: Hsla,
    pub hover: Hsla,
}
/// The field that finds people says what it is for, and is a field once it is chosen.
pub fn people(
    field: &Entity<People>,
    says: SharedString,
    icon: Option<&str>,
    on: Ground,
    window: &Window,
    cx: &App,
) -> Div {
    let handle: FocusHandle = field.focus_handle(cx);
    let writes = handle.is_focused(window) || !field.read(cx).typed(cx).is_empty();
    div()
        .relative()
        .child(field.clone())
        .children((!writes).then(|| {
            row()
                .id("says")
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(36.))
                .bg(on.ground)
                .child(
                    row()
                        .w_full()
                        .h(px(28.))
                        .px(px(OUT))
                        .gap(px(8.))
                        .rounded(px(6.))
                        .cursor_text()
                        .bg(on.rest)
                        .text_color(on.ink)
                        .hover(|line| line.bg(on.hover))
                        .children(icon.map(|icon| symbol(icon).size(px(16.)).flex_none()))
                        .child(div().truncate().child(ows_ui::cut::cut(says))),
                )
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.prevent_default();
                    handle.focus(window, cx);
                })
        }))
}

/// A choice in words, with the others in a menu, on the ground of a field.
pub fn choice<T: Clone + PartialEq + 'static>(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    options: Vec<(T, SharedString)>,
    chosen: &T,
    enabled: bool,
    choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    let paint = cx.paint();
    let field = ButtonCustomVariant::new(cx)
        .color(paint.surface_container)
        .foreground(paint.on_surface)
        .hover(paint.surface_container_high)
        .active(paint.surface_container_highest);
    crate::choice::offered(
        id.into(),
        label.into(),
        options,
        chosen,
        enabled,
        choose,
        move |button| {
            // The component draws a fifth of the variant's color while the pointer is elsewhere: it is named again.
            let button = button.custom(field).bg(paint.surface_container).px(px(OUT));
            button.text_size(px(14.)).font_normal()
        },
    )
}
/// What can be added or opened here, in the color of what can be pressed.
pub fn act(id: &'static str, label: impl Into<SharedString>, cx: &App) -> Button {
    small_button(id)
        .ghost()
        .px(px(OUT))
        .text_size(px(14.))
        .font_normal()
        .text_color(cx.paint().primary)
        .label(label)
}
