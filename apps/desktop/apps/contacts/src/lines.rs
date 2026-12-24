//! What every list of people here is made of: the names over the columns, a line that opens somebody, its cells, and
//! the face that gives its place to a box to choose with. The lists share it, so that their columns line up.

use gpui::{App, Div, IntoElement, Role, SharedString, Stateful, div, prelude::*, px};
use ows_ui::cut::cut;
use ows_ui::{
    Paints,
    parts::{quiet, row},
    pieces::list_head,
};

/// How much of a line's width each kind of column takes.
pub mod share {
    pub const NAME: f32 = 1.1;
    pub const EMAIL: f32 = 1.4;
    pub const PHONE: f32 = 0.9;
    pub const WORK: f32 = 1.4;
    pub const LABELS: f32 = 0.8;
}
/// How wide a line's face is, and the place over it.
pub const FACE: f32 = 32.;

/// The names over the columns, the people's own first. Over the faces is the place of the box that chooses everybody.
pub fn names(
    everybody: Option<Div>,
    columns: impl IntoIterator<Item = (f32, SharedString)>,
    cx: &App,
) -> Div {
    use ows_ui::Words;
    let own = (share::NAME, cx.text("contacts.person"));
    let columns = std::iter::once(own).chain(columns);
    list_head(cx)
        .child(
            row()
                .flex_none()
                .w(px(FACE))
                .justify_center()
                .children(everybody),
        )
        .children(columns.map(|(share, text)| cell(share, text)))
}

/// What a column shows of somebody.
pub fn cell(share: f32, text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .flex_grow(share)
        .min_w_0()
        .truncate()
        .child(cut(text))
}

/// A line that opens somebody. It stands in from the edges: its ground is a rounded field, and what is in it begins
/// where the title over the list does.
pub fn line(id: &str, name: &str, on: bool, height: f32, cx: &App) -> Stateful<Div> {
    let paint = cx.paint();
    row()
        .id(SharedString::from(id.to_owned()))
        .group("line")
        .role(Role::Button)
        .aria_label(SharedString::from(name.to_owned()))
        .relative()
        .w_full()
        .h(px(height))
        .px(px(8.))
        .gap(px(12.))
        .rounded(px(6.))
        .cursor_pointer()
        .map(|line| {
            if on {
                line.bg(paint.primary_container)
            } else {
                line.hover(|line| line.bg(paint.state_hover))
            }
        })
}
/// Puts a line in from the edges of its list.
pub fn inset(line: impl IntoElement) -> Div {
    div().flex_none().w_full().px(px(8.)).child(line)
}

/// A face that gives its place to a box under the pointer, and as long as the box is ticked.
pub fn face_or_box(face: impl IntoElement, tick: Div, size: f32, ticked: bool) -> Div {
    let face = div().child(face).map(|face| {
        if ticked {
            face.invisible()
        } else {
            face.group_hover("line", |face| face.opacity(0.))
        }
    });
    let tick = row()
        .absolute()
        .inset_0()
        .justify_center()
        .child(tick)
        .when(!ticked, |tick| {
            tick.opacity(0.)
                .group_hover("line", |tick| tick.opacity(1.))
        });
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .child(face)
        .child(tick)
}

/// The words over a list that say what it holds.
pub fn lead(text: SharedString, cx: &App) -> Div {
    quiet(text, cx).px(px(16.)).py(px(8.))
}
