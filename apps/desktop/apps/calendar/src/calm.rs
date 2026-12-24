//! The fields of the event's form, which all have the same quiet line around them, and the color of the focus while they
//! are written in: as low as a line of words beside the week, and as high as all fields of the client in the full form.

use crate::model::{COLORS, color};
use gpui::{
    AnyElement, App, Div, Entity, FocusHandle, Focusable, Hsla, MouseButton, Pixels, SharedString,
    Stateful, Window, div, prelude::*, px,
};
use gpui_component::{
    Sizable, StyledExt,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    color_picker::{ColorPicker, ColorPickerState},
    date_picker::{DatePicker, DatePickerState},
    input::{Input, InputState},
    time_field::{TimeField, TimeFieldState},
};
use ows_ui::{
    Named, Paints,
    look::over,
    parts::{glyph, row, small_button, symbol},
    pick::People,
};

/// How far such a field stands out to the left, so that its words begin where the words over it do.
pub const OUT: f32 = 8.;

/// How high a field of the small form is, and one of the full form.
pub const LOW: f32 = 28.;
pub const HIGH: f32 = 36.;
/// The room beside the words of a field.
fn inset(high: f32) -> f32 {
    if high > LOW { 12. } else { OUT }
}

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
        .border_color(if writes {
            paint.focus_ring
        } else {
            paint.soft_line()
        })
}

/// A line of text.
pub fn text(
    id: &'static str,
    state: &Entity<InputState>,
    high: f32,
    window: &Window,
    cx: &App,
) -> Div {
    let writes = state.focus_handle(cx).is_focused(window);
    let field = Input::new(state)
        .appearance(false)
        .h(px(high - 2.))
        .px(px(inset(high) - 1.))
        .py_0()
        .text_size(px(14.));
    div()
        .relative()
        .ml(px(-OUT))
        .child(place(id, writes, cx).h(px(high)).child(field))
        .named(id)
}

/// The title of what is made or changed: the largest words of the form, over a line of their own that is as wide as the
/// fields under it.
pub fn title(
    id: &'static str,
    state: &Entity<InputState>,
    high: f32,
    window: &Window,
    cx: &App,
) -> Div {
    let paint = cx.paint();
    let writes = state.focus_handle(cx).is_focused(window);
    let field = Input::new(state)
        .appearance(false)
        .h(px(32.))
        .px(px(inset(high)))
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
    high: f32,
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
    let (field, room) = (place(id, writes, cx).h(px(high)), inset(high) - OUT);
    // The component's own sign is much smaller than those of the lines.
    let sign = row()
        .absolute()
        .right(px(room + 5.))
        .top(px((high - 22.) / 2.))
        .size(px(20.))
        .justify_center()
        .bg(cx.paint().surface)
        .text_color(cx.paint().on_surface_variant)
        .child(symbol("event").size(px(16.)));
    let field = field.w(px(152. + 2. * room)).px(px(room));
    let field = field.child(picker).child(sign);
    div().relative().flex_none().child(field).named(id)
}

/// A time of the day.
pub fn time(
    id: &'static str,
    state: &Entity<TimeFieldState>,
    high: f32,
    window: &Window,
    cx: &App,
) -> Div {
    let line = cx.paint().soft_line();
    let writes = state.focus_handle(cx).is_focused(window);
    let field = TimeField::new(state)
        .small()
        .h(px(high))
        .px(px(inset(high) - OUT))
        .text_size(px(14.))
        .rounded(px(6.))
        .bg(gpui::transparent_black())
        .when(!writes, |field| field.border_color(line));
    div().relative().flex_none().child(field).named(id)
}

/// The colors of the ground that a field for people lies on.
#[derive(Clone, Copy)]
pub struct Ground {
    pub ground: Hsla,
    /// The field's own, while nobody writes in it.
    pub rest: Hsla,
    pub line: Hsla,
    pub ink: Hsla,
    pub hover: Hsla,
}
/// The field that finds people says what it is for, and is a field once it is chosen.
pub fn people(
    field: &Entity<People>,
    says: SharedString,
    icon: Option<&str>,
    on: Ground,
    high: f32,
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
                        .h(px(high))
                        .px(px(inset(high)))
                        .gap(px(8.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(on.line)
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

/// A choice in words, with the others in a menu.
pub fn choice<T: Clone + PartialEq + 'static>(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    options: Vec<(T, SharedString)>,
    chosen: &T,
    enabled: bool,
    high: f32,
    choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    crate::choice::offered(
        id.into(),
        label.into(),
        options,
        chosen,
        enabled,
        choose,
        move |button| {
            // Between lines of words a frame would stand out; among fields it is one of them.
            let button = button.when(high <= LOW, |button| button.ghost());
            let button = button.h(px(high)).px(px(inset(high)));
            button.text_size(px(14.)).font_normal()
        },
    )
}

/// A color, with the others behind it.
pub fn hue(
    id: &'static str,
    state: &Entity<ColorPickerState>,
    now: Hsla,
    label: SharedString,
    high: f32,
    cx: &App,
) -> Div {
    let paint = cx.paint();
    // The room for the dot belongs to what is pressed.
    let more = glyph("keyboard_arrow_down")
        .ml(px(inset(high) + 19.))
        .mr(px(inset(high) - 3.))
        .my(px((high - 20.) / 2.));
    let picker = ColorPicker::new(state)
        .small()
        .icon(more)
        .accessibility_label(label)
        .featured_colors(COLORS.iter().map(|hex| color(hex)).collect());
    let dot = div()
        .absolute()
        .left(px(inset(high) - 1.))
        .top(px((high - 16.) / 2.))
        .size(px(14.))
        .rounded_full()
        .bg(now);
    div()
        .relative()
        .flex_none()
        .h(px(high))
        .rounded(px(6.))
        .border_1()
        .border_color(paint.soft_line())
        .hover(|field| field.bg(paint.state_hover))
        .child(picker)
        .child(dot)
        .named(id)
}

/// What can be added or opened here. It has a ground and no line, which tells it from what is written in or chosen.
pub fn act(id: &'static str, label: impl Into<SharedString>, high: f32, cx: &App) -> Button {
    let paint = cx.paint();
    let ground = |share| over(paint.primary, share, paint.surface);
    let look = ButtonCustomVariant::new(cx)
        .color(ground(0.09))
        .foreground(paint.primary)
        .hover(ground(0.15))
        .active(ground(0.2));
    small_button(id)
        .custom(look)
        // The component draws a fifth of the look's color while the pointer is elsewhere: it is named again.
        .bg(ground(0.09))
        .h(px(high))
        .px(px(inset(high)))
        .text_size(px(14.))
        .font_normal()
        .text_color(paint.primary)
        .label(label)
}
