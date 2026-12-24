//! The list of Home beside a conversation: as wide as one draws it, and as it was after two clicks on the line between
//! them. The width is a part of the room there is, and is kept on this computer.

use crate::{Chat, HOME, LEAST};
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, DragMoveEvent, EmptyView, IntoElement,
    ParentElement, Pixels, Styled, div, prelude::*, px,
};
use gpui_component::tooltip::Tooltip;
use ows_ui::{Named, Paints, Words, Workspace, parts::row};

/// Under which name the client keeps the part.
const SHARE: &str = "chat.homeShare";
/// The least the list can be read in.
const LIST: Pixels = px(320.);
/// How wide the line is where one takes it.
const GRIP: f32 = 8.;

struct Grip;

pub fn kept(cx: &App) -> Option<f32> {
    let share: Option<f32> = Workspace::of(cx).store.choice(SHARE);
    share.filter(|share| *share > 0. && *share < 1.)
}
/// How wide the list is where `room` is for it and a conversation.
pub fn width(share: Option<f32>, room: Pixels) -> Pixels {
    let wanted = share.map_or(HOME, |share| room * share);
    wanted.min(room - LEAST).max(LIST)
}

impl Chat {
    /// The list of Home with something beside it.
    pub fn beside_home(
        &self,
        view: AnyElement,
        list: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let hint = cx.text("chat.home.resize");
        let grip = div()
            .id("home-grip")
            .absolute()
            .top_0()
            .bottom_0()
            .left(list - px(GRIP / 2.))
            .w(px(GRIP))
            .cursor_col_resize()
            .hover(|grip| grip.bg(paint.primary.opacity(0.4)))
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .on_drag(Grip, |_, _, _, cx| cx.new(|_| EmptyView))
            .on_click(cx.listener(|this, click: &ClickEvent, _, cx| {
                if click.click_count() == 2 {
                    this.home_share = None;
                }
                Workspace::of(cx).store.choose(SHARE, &this.home_share);
                cx.notify();
            }))
            .named("home-grip");
        let list = div()
            .w(list)
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(paint.outline_variant)
            .child(self.home.clone());
        row()
            .relative()
            .items_start()
            .size_full()
            .on_drag_move(cx.listener(|this, drag: &DragMoveEvent<Grip>, _, cx| {
                let (room, at) = (drag.bounds.size.width, drag.event.position.x);
                let list = (at - drag.bounds.left()).min(room - LEAST).max(LIST);
                this.home_share = Some(list / room);
                cx.notify();
            }))
            .on_drop(cx.listener(|this, _: &Grip, _, cx| {
                Workspace::of(cx).store.choose(SHARE, &this.home_share);
            }))
            .child(list)
            .child(div().flex_1().min_w_0().h_full().child(view))
            .child(grip)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_can_be_read() {
        assert_eq!(width(None, px(1000.)), px(360.));
        assert_eq!(width(Some(0.5), px(1000.)), px(500.));
        assert_eq!(width(Some(0.9), px(1000.)), px(640.));
        assert_eq!(width(Some(0.1), px(1000.)), px(320.));
    }
}
