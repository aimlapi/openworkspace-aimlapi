//! The parts every app is drawn with. They follow the client's one arrangement: a list on the left in the palette's
//! own color, and the content on the right. What `gpui-component` has is used as it is; these are what it has not.

use crate::{
    look::{Paints, contrast, of_person, over},
    palette::AVATARS,
    picture::picture,
    workspace::Words,
};
use gpui::{
    Animation, AnimationExt, AnyElement, App, BoxShadow, ClickEvent, Div, ElementId, Entity,
    FocusHandle, Focusable, FontWeight, Hsla, Image, ImageFormat, ImageSource, InteractiveElement,
    IntoElement, ParentElement, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, ease_in_out, img, prelude::*, px, relative,
};
use gpui_component::{
    Disableable, Icon, Sizable, WindowExt,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    dialog::Dialog,
    input::{Input, InputState, Textarea, TextareaState},
    menu::PopupMenuItem,
    notification::Notification,
    scroll::ScrollableElement,
    skeleton::Skeleton,
    switch::Switch,
};
use ows_client::CallError;
use std::{
    panic::Location,
    rc::Rc,
    sync::{Arc, LazyLock},
    time::Duration,
};

/// An icon of `icons/`, by its name.
pub fn symbol(name: &str) -> Icon {
    Icon::empty().path(format!("symbols/{name}.svg"))
}

/// A name by which the tour finds an element, and clicks it. A person sees nothing of it.
pub trait Named: Sized {
    fn named(self, name: impl Into<String>) -> Self;
}
impl<E: ParentElement> Named for E {
    #[cfg(not(feature = "testing"))]
    fn named(self, _: impl Into<String>) -> Self {
        self
    }
    #[cfg(feature = "testing")]
    fn named(self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.child(
            gpui::canvas(
                move |bounds, window, _| crate::tour::stands(name, bounds, window),
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }
}

/// A field that cannot be written in now. The components fill it with the color of its line, too dark to read what it
/// holds, so it is `field.off(…, cx)` and not `field.disabled(…)`.
pub trait Off: Styled {
    fn off(self, off: bool, cx: &App) -> Self;
}
macro_rules! off {
    ($field:ty) => {
        impl Off for $field {
            fn off(self, off: bool, cx: &App) -> Self {
                let field = self.disabled(off);
                if off {
                    field.bg(cx.paint().surface_container)
                } else {
                    field
                }
            }
        }
    };
}
off!(Input);
off!(Textarea);

pub fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub fn column() -> Div {
    div().flex().flex_col()
}

/// An icon in a button beside its words. A button sizes the icon it is given by its own steps, all smaller than the
/// pack's 18 pixels; the least size holds against them.
pub fn glyph(name: &str) -> Icon {
    symbol(name).min_size(px(18.))
}

/// The pack's sizes of a control (`interfaces/slack/skin/controls.css`): 36 pixels in a form or a dialog, 28 in a head,
/// a card or a line, 24 inside of something small. A button that is a link in a text keeps the text's own size, with
/// `Button::new(…).link()`.
pub fn button(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .h(px(36.))
        .px(px(14.))
        .font_weight(FontWeight::MEDIUM)
}
pub fn small_button(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .small()
        .h(px(28.))
        .px(px(10.))
        .font_weight(FontWeight::MEDIUM)
}
pub fn tiny_button(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .xsmall()
        .h(px(24.))
        .px(px(8.))
        .font_weight(FontWeight::MEDIUM)
}
/// A field of one line, in the same sizes. `Input::h` is about fields of several lines, so the style's is named.
pub fn input(state: &Entity<InputState>, cx: &App) -> Input {
    let line = cx.paint().line();
    let field = Styled::h(Input::new(state), px(36.));
    field.py_0().px(px(12.)).border_color(line)
}
pub fn small_input(state: &Entity<InputState>, cx: &App) -> Input {
    let line = cx.paint().line();
    let field = Styled::h(Input::new(state), px(28.));
    field
        .py_0()
        .px(px(8.))
        .text_size(px(13.))
        .border_color(line)
}
/// A field of several lines.
pub fn area(state: &Entity<TextareaState>, cx: &App) -> Textarea {
    Textarea::new(state).border_color(cx.paint().line())
}
/// On or off at once, without a button that saves it. On is green, as the pack has it.
pub fn switch(id: impl Into<ElementId>, cx: &App) -> Switch {
    Switch::new(id).color(cx.paint().success)
}

/// A button that is only an icon: its label is read aloud and shown on hover.
pub fn icon_button(id: impl Into<ElementId>, icon: &str, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        .size(px(28.))
        // A button with a child, such as the tour's name, has the padding of one with words.
        .p_0()
        .icon(glyph(icon))
        .accessibility_label(label.clone())
        .tooltip(label)
        // Over the button it would cover the title or the field the button belongs to.
        .tooltip_placement(gpui_component::Placement::Bottom)
}
/// The same where there is little room, such as in a line of a list or in a chip.
pub fn tiny_icon_button(
    id: impl Into<ElementId>,
    icon: &str,
    label: impl Into<SharedString>,
) -> Button {
    icon_button(id, icon, label)
        .size(px(24.))
        .icon(symbol(icon).min_size(px(16.)))
}

/// The same on the bar over the window, in its colors.
pub fn bar_button(
    id: impl Into<ElementId>,
    icon: &str,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    on_ground(icon_button(id, icon, label), cx.paint().on_chrome, cx)
}

/// The same with a mark that has colors of its own, such as the star of the agents.
pub fn bar_mark(
    id: impl Into<ElementId>,
    mark: impl IntoElement,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let label = label.into();
    let button = Button::new(id)
        .size(px(28.))
        .p_0()
        .child(mark)
        .accessibility_label(label.clone())
        .tooltip(label)
        .tooltip_placement(gpui_component::Placement::Bottom);
    on_ground(button, cx.paint().on_chrome, cx)
}

/// The same in the list on the left, in its colors.
pub fn side_button(
    id: impl Into<ElementId>,
    icon: &str,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    side_row_button(id, icon, label, false, cx)
}

/// The same in a row of that list, which has colors of its own while it is open.
pub fn side_row_button(
    id: impl Into<ElementId>,
    icon: &str,
    label: impl Into<SharedString>,
    open: bool,
    cx: &App,
) -> Button {
    let paint = cx.paint();
    let on = if open {
        paint.on_chrome_selected
    } else {
        paint.on_chrome_container
    };
    on_ground(icon_button(id, icon, label), on, cx)
}
/// The one filled button over the list on the left. Where the primary color is lost on the chrome, as blue on navy, it
/// has the chrome's own colors the other way round; it is told apart from the content's filled button then, too.
pub fn side_main(id: impl Into<ElementId>, cx: &App) -> Button {
    let (paint, button) = (cx.paint(), small_button(id));
    if contrast(paint.primary, paint.chrome_container) >= 3. {
        return button.primary();
    }
    let ground = |share| over(paint.on_chrome_container, share, paint.chrome_container);
    let own = ButtonCustomVariant::new(cx)
        .color(ground(0.94))
        .foreground(paint.chrome_container)
        .hover(ground(1.))
        .active(ground(0.84));
    // The component draws a fifth of a variant's color while the pointer is elsewhere: it is named again.
    button.custom(own).bg(ground(0.94))
}
/// What a row of the list on the left offers beside itself, such as its menu. It is seen under the pointer and with the
/// keyboard's focus, so that a column of the same sign does not stand beside every list. The row is the `group`; `draw`
/// gives the button its focus.
pub fn on_row(
    id: impl Into<ElementId>,
    group: impl Into<SharedString>,
    draw: impl FnOnce(&FocusHandle) -> AnyElement + 'static,
) -> OnRow {
    OnRow {
        id: id.into(),
        group: group.into(),
        draw: Box::new(draw),
    }
}
#[derive(IntoElement)]
pub struct OnRow {
    id: ElementId,
    group: SharedString,
    draw: Box<dyn FnOnce(&FocusHandle) -> AnyElement>,
}
impl RenderOnce for OnRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = window.use_keyed_state(self.id, cx, |_, cx| cx.focus_handle());
        let focus = focus.read(cx).clone();
        div()
            .flex_none()
            .when(!focus.is_focused(window), |place| {
                place
                    .opacity(0.)
                    .group_hover(self.group, |place| place.opacity(1.))
            })
            .child((self.draw)(&focus))
    }
}

/// A button without a ground of its own, on one that is not the content's.
fn on_ground(button: Button, on: Hsla, cx: &App) -> Button {
    button.custom(
        ButtonCustomVariant::new(cx)
            .foreground(on)
            .hover(on.opacity(0.14))
            .active(on.opacity(0.24)),
    )
}

/// The field that searches in the list on the left. It lies in the list's own color until it is written in.
pub fn side_input(
    state: &Entity<InputState>,
    hint: impl Into<SharedString>,
    window: &Window,
    cx: &App,
) -> Div {
    let paint = cx.paint();
    let on = paint.on_chrome_container;
    let writes = state.read(cx).focus_handle(cx).is_focused(window);
    let icon = symbol("search").size(px(16.));
    let field = small_input(state, cx).cleanable(true);
    let place = div().relative();
    if writes {
        return place.child(field.prefix(icon.text_color(paint.on_surface_variant)));
    }
    let ground = over(on, 0.12, paint.chrome_container);
    let field = field
        .bg(ground)
        .border_color(on.opacity(0.2))
        .text_color(on)
        .prefix(icon.text_color(on.opacity(0.86)));
    // The component draws its own hint in the content's grey, which cannot be read on the chrome.
    let hint = state.read(cx).value().is_empty().then(|| {
        div()
            .absolute()
            .top(px(2.))
            .bottom(px(2.))
            .left(px(30.))
            .right(px(4.))
            .flex()
            .items_center()
            .bg(ground)
            .text_color(on.opacity(0.86))
            .child(div().truncate().child(crate::cut::cut(hint.into())))
    });
    place.child(field).children(hint)
}

/// The workspace's own mark.
pub fn brand(size: f32) -> gpui::Img {
    static MARK: LazyLock<Arc<Image>> = LazyLock::new(|| {
        let mark = include_bytes!("../../../../public/favicon.svg").to_vec();
        Arc::new(Image::from_bytes(ImageFormat::Svg, mark))
    });
    img(ImageSource::Image(MARK.clone()))
        .size(px(size))
        .flex_none()
}

/// The shadow of what lies over the content, such as a card that is lifted: the pack's `elevation.menu`.
pub fn lifted() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.), px(4.), gpui::black().opacity(0.14)).blur_radius(px(12.)),
        BoxShadow::new(px(0.), px(0.), gpui::black().opacity(0.12)).blur_radius(px(1.)),
    ]
}
/// The same for what lies flat, such as the cards of a page: its `elevation.control`.
pub fn resting() -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(1.), gpui::black().opacity(0.06)).blur_radius(px(2.))]
}

/// How wide the list on the left is, and how high its head and the content's are: they are one line.
pub const SIDE: f32 = 260.;
pub const HEAD: f32 = 49.;
/// The list on the left of an app.
pub fn side(cx: &App) -> Div {
    let paint = cx.paint();
    column()
        .w(px(SIDE))
        .flex_none()
        .h_full()
        .bg(paint.chrome_container)
        .text_color(paint.on_chrome_container)
}
pub fn side_head(title: impl Into<SharedString>, actions: impl IntoElement) -> Div {
    row()
        .justify_between()
        .h(px(HEAD))
        .flex_none()
        .pl(px(16.))
        .pr(px(10.))
        .gap(px(8.))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(16.))
                .line_height(px(22.))
                .font_weight(FontWeight::BOLD)
                .child(crate::cut::cut(title.into())),
        )
        .child(actions)
}
pub fn side_section(title: impl Into<SharedString>) -> Div {
    div()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(4.))
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight::MEDIUM)
        .opacity(0.76)
        .child(title.into())
}
/// An entry of the list. It is a button to a screen reader, and shows whether it is the one that is open.
pub fn side_row(id: impl Into<ElementId>, open: bool, cx: &App) -> Stateful<Div> {
    let paint = cx.paint();
    row()
        .id(id)
        .role(Role::Button)
        .relative()
        .gap(px(8.))
        .mx(px(8.))
        .px(px(8.))
        .min_h(px(28.))
        .rounded(px(6.))
        .cursor_pointer()
        .map(|row| {
            if open {
                row.bg(paint.chrome_selected)
                    .text_color(paint.on_chrome_selected)
                    .font_weight(FontWeight::MEDIUM)
            } else {
                row.hover(|row| row.bg(paint.chrome_hover))
            }
        })
}

/// The head of the content: what is open, and what can be done with it.
pub fn main_head(cx: &App) -> Div {
    row()
        .h(px(HEAD))
        .flex_none()
        .px(px(16.))
        .gap(px(10.))
        .border_b_1()
        .border_color(cx.paint().outline_variant)
}
pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(16.))
        .line_height(px(22.))
        .font_weight(FontWeight::BOLD)
        .min_w_0()
        .truncate()
        .child(crate::cut::cut(text.into()))
}
/// Words that stand behind others.
pub fn quiet(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(cx.paint().on_surface_variant)
        .child(text.into())
}

/// How many wait. Nothing where none does.
pub fn count(count: usize, cx: &App) -> Option<Div> {
    let paint = cx.paint();
    (count > 0).then(|| {
        row()
            .justify_center()
            .flex_none()
            .h(px(16.))
            .min_w(px(16.))
            .px(px(4.))
            .rounded_full()
            .bg(paint.error)
            .text_color(paint.on_error)
            .text_size(px(10.))
            .line_height(px(16.))
            .font_weight(FontWeight::BOLD)
            .child(if count > 99 {
                "99+".to_owned()
            } else {
                count.to_string()
            })
    })
}

/// A word on a colored ground, such as a state.
pub fn chip(text: impl Into<SharedString>, ground: Hsla, ink: Hsla) -> Div {
    row()
        .flex_none()
        .h(px(20.))
        .px(px(8.))
        .rounded(px(4.))
        .bg(ground)
        .text_color(ink)
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

pub fn card(cx: &App) -> Div {
    let paint = cx.paint();
    column()
        .bg(paint.card)
        .border_1()
        .border_color(paint.card_outline)
        .rounded(px(8.))
}

/// A person's picture, or the first letter of their name on a color of theirs.
#[derive(IntoElement)]
pub struct Avatar {
    name: SharedString,
    picture: Option<String>,
    size: f32,
    round: bool,
}
pub fn avatar(
    name: impl Into<SharedString>,
    picture: Option<impl Into<String>>,
    size: f32,
) -> Avatar {
    Avatar {
        name: name.into(),
        picture: picture.map(Into::into),
        size,
        round: true,
    }
}
impl Avatar {
    /// For what is no person: an organization, a space, an app.
    pub fn square(mut self) -> Self {
        self.round = false;
        self
    }
}
impl RenderOnce for Avatar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = px(self.size);
        let round = if self.round {
            size / 2.
        } else {
            px((self.size / 6.).clamp(3., 12.))
        };
        let shown = self.picture.and_then(|path| picture(&path, window, cx));
        let hash = self.name.bytes().fold(7u32, |hash, byte| {
            hash.wrapping_mul(31).wrapping_add(byte.into())
        });
        let color = AVATARS[hash as usize % AVATARS.len()];
        let (ground, ink) = of_person(color, cx.global::<crate::Look>().dark);
        let letter = self.name.chars().find(|letter| letter.is_alphanumeric());
        div()
            .size(size)
            .flex_none()
            .rounded(round)
            .overflow_hidden()
            .map(|frame| match shown {
                Some(picture) => frame.child(picture.size_full().rounded(round)),
                None => frame
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(ground)
                    .text_color(ink)
                    .text_size(size * 0.45)
                    .font_weight(FontWeight::MEDIUM)
                    .child(letter.unwrap_or('?').to_uppercase().to_string()),
            })
    }
}

/// Nothing is here, and why, or what to do about it.
pub fn empty(
    icon: &str,
    title: impl Into<SharedString>,
    lead: Option<SharedString>,
    cx: &App,
) -> Div {
    column()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .p(px(24.))
        .text_center()
        .child(scene(icon, cx))
        .child(
            div()
                .pt(px(10.))
                .text_size(px(16.))
                .line_height(px(22.))
                .font_weight(FontWeight::BOLD)
                .child(title.into()),
        )
        .when_some(lead, |empty, lead| {
            empty.child(
                div()
                    .max_w(px(400.))
                    .pb(px(6.))
                    .text_color(cx.paint().on_surface_variant)
                    .child(lead),
            )
        })
}
/// The picture of an empty place: its icon on a card, before shapes in the palette's softer colors.
fn scene(icon: &str, cx: &App) -> Div {
    let paint = cx.paint();
    let soft = |color: Hsla, share: f32| over(color, share, paint.surface);
    let piece = |left: f32, top: f32, wide: f32, high: f32| {
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(wide))
            .h(px(high))
    };
    div()
        .relative()
        .flex_none()
        .w(px(136.))
        .h(px(104.))
        .child(
            piece(22., 6., 92., 92.)
                .rounded_full()
                .bg(soft(paint.primary_container, 0.55)),
        )
        .child(
            piece(106., 14., 18., 18.)
                .rounded_full()
                .bg(soft(paint.secondary_container, 1.)),
        )
        .child(
            piece(8., 60., 26., 26.)
                .rounded(px(8.))
                .bg(soft(paint.tertiary_container, 1.)),
        )
        .child(
            piece(108., 72., 12., 12.)
                .rounded(px(4.))
                .bg(soft(paint.warning_container, 1.)),
        )
        .child(
            piece(38., 22., 60., 60.)
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(16.))
                .bg(paint.card)
                .shadow(lifted())
                .child(
                    symbol(icon)
                        .size(px(30.))
                        .text_color(paint.on_primary_container),
                ),
        )
}

/// What could not be read, and a way to try again.
#[track_caller]
pub fn failed(
    error: &CallError,
    retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    // Several parts of a page can fail at once. Of buttons with one id only the first would hear a click.
    let place = ElementId::CodeLocation(*Location::caller());
    let icon = if *error == CallError::Offline {
        "cloud_off"
    } else {
        "error"
    };
    empty(icon, cx.problem(error), None, cx).child(
        small_button(place)
            .icon(glyph("refresh"))
            .label(cx.text("ui.retry"))
            .on_click(retry)
            .named("retry"),
    )
}

/// The place of what is being read: a line that runs along its top, as everywhere in the workspace. A place that is
/// there soon stays quiet instead of flashing something.
pub fn waiting(cx: &App) -> Div {
    let ink = cx.paint().primary;
    let run = Animation::new(Duration::from_millis(1400))
        .repeat()
        .with_easing(ease_in_out);
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(3.))
                .overflow_hidden()
                .bg(ink.opacity(0.1))
                .child(
                    div()
                        .absolute()
                        .h_full()
                        .w(relative(0.35))
                        .rounded_full()
                        .bg(ink)
                        .with_animation("runs", run, |line, way| {
                            line.left(relative(way * 1.4 - 0.4))
                        }),
                ),
        )
        .named("waiting")
}
/// Rows that stand in for a list while it is read.
pub fn waiting_rows(rows: usize) -> Div {
    column()
        .relative()
        .w_full()
        .gap(px(14.))
        .p(px(16.))
        .children((0..rows).map(|at| {
            row()
                .gap(px(10.))
                .child(
                    div()
                        .flex_none()
                        .child(Skeleton::new().size(px(32.)).rounded_full())
                        .named("waiting"),
                )
                .child(
                    Skeleton::new()
                        .h(px(12.))
                        .w(px([180., 130., 160., 110.][at % 4]))
                        .rounded(px(4.)),
                )
        }))
        .named("waiting")
}

/// An entry of a menu, with an icon and a name the tour finds. An empty icon leaves its place free, for the entries
/// beside the one that is ticked.
pub fn menu_item(
    name: impl Into<SharedString>,
    icon: &'static str,
    label: impl Into<SharedString>,
) -> PopupMenuItem {
    let (name, label) = (name.into(), label.into());
    let read = label.clone();
    PopupMenuItem::element(move |_, _| {
        row()
            .relative()
            .gap(px(10.))
            .child(
                div()
                    .size(px(18.))
                    .children((!icon.is_empty()).then(|| symbol(icon).size(px(18.)))),
            )
            .child(label.clone())
            .named(name.clone())
    })
    .accessibility_label(read)
}

/// Says that something was done. The same words again take the place of those that are there, as one setting after
/// another says that it is saved.
pub fn toast(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    struct Done;
    let text = text.into();
    let note = Notification::success(text.clone()).id1::<Done>(text);
    window.push_notification(note, cx);
}
/// Says that something was done, with a button that takes it back or leads on. It goes by itself after a while, and
/// when the next one comes: only what was done last is taken back.
pub fn toast_with(
    text: impl Into<SharedString>,
    action: impl Into<SharedString>,
    then: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    offer_toast(text.into(), action.into(), Rc::new(then), window, cx);
}
fn offer_toast(
    text: SharedString,
    action: SharedString,
    then: Then,
    window: &mut Window,
    cx: &mut App,
) {
    struct Last;
    let note = Notification::success(text)
        .id::<Last>()
        .action(move |_, _, cx| {
            let then = then.clone();
            small_button("toast-action")
                .label(action.clone())
                .on_click(cx.listener(move |note, _, window, cx| {
                    note.dismiss(window, cx);
                    then(window, cx);
                }))
                .named("toast-action")
        })
        .autohide(true);
    window.push_notification(note, cx);
}
/// Says why something is not done as it was asked.
pub fn toast_note(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    window.push_notification(Notification::warning(text.into()), cx);
}
/// Says that something did not work, and why. The same problem again takes the place of the one that is there.
pub fn toast_problem(error: &CallError, window: &mut Window, cx: &mut App) {
    struct Problem;
    let text = cx.problem(error);
    let note = Notification::error(text.clone()).id1::<Problem>(text);
    window.push_notification(note, cx);
}

/// Asks before something that cannot be taken back, or reaches others. `danger` is for what destroys: then Enter does
/// not agree.
pub fn confirm(
    title: impl Into<SharedString>,
    lead: impl Into<SharedString>,
    action: impl Into<SharedString>,
    danger: bool,
    then: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let mut ask = Ask::new(title, action).width(440.);
    ask.danger = danger;
    ask.sure(lead.into(), Rc::new(then), window, cx);
}

/// A dialog that asks for something: a title, what is asked, and a button that does it beside Cancel. Enter does it
/// too. The tour finds the buttons as `confirm` and `cancel`.
pub struct Ask {
    pub title: SharedString,
    pub action: SharedString,
    pub width: f32,
    /// What it does destroys something.
    pub danger: bool,
    /// What it does reaches others, such as a decision: it waits for a click, as what destroys does.
    pub careful: bool,
    /// Its only button closes it.
    pub closes: bool,
    /// Whether something written would be lost if it closed now.
    pub unsaved: Option<Unsaved>,
    /// Whether there is something to do yet. Until then the button waits.
    pub ready: Option<Ready>,
}
/// What a dialog is made of, whatever it asks: the dialog itself is then there once, and not for every question.
type Body = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type Agreed = dyn Fn(&mut Window, &mut App) -> bool;
type Then = Rc<dyn Fn(&mut Window, &mut App)>;
pub type Unsaved = Rc<dyn Fn(&App) -> bool>;
pub type Ready = Rc<dyn Fn(&App) -> bool>;
impl Ask {
    pub fn new(title: impl Into<SharedString>, action: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            action: action.into(),
            width: 480.,
            danger: false,
            careful: false,
            closes: false,
            unsaved: None,
            ready: None,
        }
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    /// For what reaches others: Enter does not do it, and Cancel has the focus.
    pub fn careful(mut self) -> Self {
        self.careful = true;
        self
    }

    /// For what only shows something, or where each change holds at once: there is nothing to cancel.
    pub fn closes(mut self) -> Self {
        self.closes = true;
        self
    }

    /// For a longer form: closing it asks first where `unsaved` says that something written would be lost.
    pub fn guard(mut self, unsaved: impl Fn(&App) -> bool + 'static) -> Self {
        self.unsaved = Some(Rc::new(unsaved));
        self
    }
    /// For what has to be found out or written first: until `ready` says so, the button cannot be pressed.
    pub fn ready(mut self, ready: impl Fn(&App) -> bool + 'static) -> Self {
        self.ready = Some(Rc::new(ready));
        self
    }
    /// Whether the dialog may close now. Where something would be lost it stays, and the question lies over it.
    fn leave(unsaved: Option<&Unsaved>, window: &mut Window, cx: &mut App) -> bool {
        if !unsaved.is_some_and(|unsaved| unsaved(cx)) {
            return true;
        }
        confirm(
            cx.text("ui.discard.title"),
            cx.text("ui.discard.lead"),
            cx.text("ui.discard"),
            true,
            |window, cx| window.close_dialog(cx),
            window,
            cx,
        );
        false
    }

    /// `body` draws what is asked, usually a view with fields. `then` answers whether the dialog may close.
    pub fn open(
        self,
        body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        then: impl Fn(&mut Window, &mut App) -> bool + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.show(Box::new(body), Rc::new(then), window, cx);
    }

    /// Asks whether something is to be done, and does it.
    fn sure(self, lead: SharedString, then: Then, window: &mut Window, cx: &mut App) {
        self.open(
            move |_, _| div().child(lead.clone()).into_any_element(),
            move |window, cx| {
                // The dialog gives the focus back as it closes. What follows comes after it, and may put it elsewhere.
                let then = then.clone();
                window.defer(cx, move |window, cx| then(window, cx));
                true
            },
            window,
            cx,
        );
    }

    fn show(self, body: Body, then: Rc<Agreed>, window: &mut Window, cx: &mut App) {
        let cancel = cx.text("ui.cancel");
        window.open_dialog(cx, move |dialog, window, cx| {
            let (entered, clicked) = (then.clone(), then.clone());
            let (left, escaped) = (self.unsaved.clone(), self.unsaved.clone());
            let ready = self.ready.as_ref().is_none_or(|ready| ready(cx));
            let agree = button("confirm")
                .label(self.action.clone())
                .disabled(!ready);
            let agree = if self.danger {
                agree.danger()
            } else {
                agree.primary()
            };
            let waits = self.danger || self.careful;
            // The first in the order of Tab has the focus: the action, unless it destroys.
            let cancel = (!self.closes).then(|| {
                button("cancel")
                    .tab_index(if waits { 0 } else { 1 })
                    .label(cancel.clone())
                    .on_click(move |_, window, cx| {
                        if Self::leave(left.as_ref(), window, cx) {
                            window.close_dialog(cx);
                        }
                    })
                    .named("cancel")
            });
            framed(dialog, self.title.clone(), self.width)
                .child(body(window, cx))
                .footer(
                    row()
                        .w_full()
                        .justify_end()
                        .gap(px(8.))
                        .children(cancel)
                        .child(agree.named("confirm").on_click(move |_, window, cx| {
                            if clicked(window, cx) {
                                window.close_dialog(cx);
                            }
                        })),
                )
                .on_cancel(move |_, window, cx| Self::leave(escaped.as_ref(), window, cx))
                .on_ok(move |_, window, cx| ready && !waits && entered(window, cx))
        });
    }
}

/// What every dialog has: its width, the room around what it shows, its letters and its title. Enter belongs to the
/// field it is pressed in: a dialog that does something on Enter says so with `on_ok`, and no other closes on it.
pub fn framed(dialog: Dialog, title: impl IntoElement, width: f32) -> Dialog {
    dialog
        .on_ok(|_, _, _| false)
        .w(px(width))
        .p(px(24.))
        .text_size(px(14.))
        .line_height(px(20.))
        .title(dialog_title(title))
}
/// The title of a dialog that is framed otherwise.
pub fn dialog_title(title: impl IntoElement) -> Div {
    div()
        .pr(px(28.))
        .text_size(px(20.))
        .line_height(px(28.))
        .font_weight(FontWeight::BOLD)
        .child(title)
}

/// A line of a form or of details: what it is, and what it holds.
pub fn field(label: impl Into<SharedString>, value: impl IntoElement, cx: &App) -> Div {
    column().gap(px(4.)).child(quiet(label, cx)).child(value)
}

/// A part of a page: what it is, what it means, and what it holds.
pub fn part(
    title: impl Into<SharedString>,
    lead: Option<SharedString>,
    body: impl IntoElement,
    cx: &App,
) -> Div {
    let paint = cx.paint();
    column()
        .gap(px(14.))
        .p(px(16.))
        .bg(paint.card)
        .border_1()
        .border_color(paint.card_outline)
        .rounded(px(8.))
        .child(
            column()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(22.))
                        .font_weight(FontWeight::BOLD)
                        .child(title.into()),
                )
                .children(lead.map(|lead| quiet(lead, cx))),
        )
        .child(body)
}

/// For what acts on a click and is no button, such as a line of a list: Tab reaches it, Enter and Space do what a click
/// does, and whoever comes by the keyboard sees a ring where they are.
pub trait Pressed: StatefulInteractiveElement + Styled {
    fn pressed(self, ring: Hsla) -> Self {
        let ring = BoxShadow::new(px(0.), px(0.), ring)
            .spread_radius(px(2.))
            .inset();
        self.cursor_pointer()
            .tab_index(0)
            .focus_visible(|line| line.shadow(vec![ring]))
    }
}
impl<E: StatefulInteractiveElement + Styled> Pressed for E {}

/// A small control that begins a line, such as a tick: named where it stands, and not over the whole line.
pub fn pointed(control: impl IntoElement, name: impl Into<String>) -> Div {
    row().child(div().relative().child(control).named(name))
}

/// The part of a pane that scrolls, with its content in the middle and no wider than `width`. Under the last line
/// stays room, so that a message in the corner never lies over its buttons.
pub fn pane(name: impl Into<String>, width: f32, content: Div) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            div().size_full().overflow_y_scrollbar().child(
                content
                    .w_full()
                    .max_w(px(width))
                    .mx_auto()
                    .p(px(20.))
                    .pb(px(88.)),
            ),
        )
        .named(name)
}

/// A strip above the content that says something about all of it.
pub fn banner(icon: &str, text: impl Into<SharedString>, cx: &App) -> Div {
    let paint = cx.paint();
    row()
        .flex_none()
        .gap(px(8.))
        .px(px(16.))
        .py(px(8.))
        .bg(paint.warning_container)
        .text_color(paint.on_warning_container)
        .child(symbol(icon).size(px(18.)))
        .child(div().min_w_0().child(text.into()))
}

/// A list of anything, for `children`.
pub type Parts = Vec<AnyElement>;
