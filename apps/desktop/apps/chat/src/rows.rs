//! One conversation in the list on the left, and the threads that are open in it, which unfold below it.

use crate::{
    Chat,
    faces::room_face,
    marks,
    place::RoomPlace,
    secretary,
    wire::{ListThreads, Post, Room},
};
use gpui::{
    AnyElement, AppContext, Context, FontWeight, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, Render, SharedString, Styled, Subscription, Window, div,
    prelude::*, px,
};
use gpui_component::tooltip::Tooltip;
use ows_api::chat;
use ows_ui::{
    Calls, Loaded, Named, Paints, Words, Workspace, enter, open,
    parts::{Parts, quiet, side_row, side_row_button, symbol, waiting_rows},
};
use std::collections::HashMap;

/// How high a conversation is in the list: its picture has air above and below.
pub const LINE: f32 = 32.;
/// What belongs to a section stands under its name, with the arrow that unfolds it in the margin: where its picture
/// begins in the row, and its name.
pub const FACES: f32 = 20.;
pub const NAMES: f32 = FACES + 24. + 8.;

/// How many threads unfold. All of them are a click further.
const FEW: i64 = 5;

/// The conversations whose threads are unfolded in the list, and those threads.
pub struct Branches {
    open: HashMap<String, Loaded<Vec<Post>>>,
    _follows: Subscription,
}
impl Branches {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let follows = cx.follow(
            &["chat.message.", "chat.thread.", "chat.read."],
            |this, cx| {
                let open: Vec<_> = this.open.keys().cloned().collect();
                open.into_iter().for_each(|room| this.read(room, cx));
            },
        );
        Self {
            open: HashMap::new(),
            _follows: follows,
        }
    }
    fn toggle(&mut self, room: &str, cx: &mut Context<Self>) {
        if self.open.remove(room).is_none() {
            self.open.insert(room.to_owned(), Loaded::Waiting);
            self.read(room.to_owned(), cx);
        }
        cx.notify();
    }
    fn read(&mut self, room: String, cx: &mut Context<Self>) {
        let input = chat::ThreadListInput {
            conversation: Some(room.clone()),
            resolution: Some("open".into()),
            followed_first: Some(true),
            limit: Some(FEW),
            ..Default::default()
        };
        cx.call::<ListThreads>(input, move |this, answer, cx| {
            if let Some(threads) = this.open.get_mut(&room) {
                threads.take(answer);
                cx.notify();
            }
        });
    }
}

/// A conversation that is dragged to another section, or a section that is dragged to another place.
#[derive(Clone)]
pub struct Dragged {
    pub id: String,
    pub name: SharedString,
}
impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        div()
            .px(px(10.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(paint.chrome_selected)
            .text_color(paint.on_chrome_selected)
            .child(self.name.clone())
    }
}

impl Chat {
    /// A conversation, with its threads below it where they are unfolded.
    pub fn room_rows(&self, room: &Room, cx: &Context<Self>) -> Parts {
        let mut out = vec![self.room_row(room, cx)];
        let Some(threads) = self.branches.read(cx).open.get(&room.id) else {
            return out;
        };
        let note = |words: SharedString, cx: &Context<Self>| {
            let words = quiet(words, cx).text_size(px(12.));
            words.pl(px(NAMES + 8.)).py(px(4.)).into_any_element()
        };
        match threads {
            Loaded::Waiting => out.push(waiting_rows(1).into_any_element()),
            Loaded::Failed(error) => out.push(note(cx.problem(error), cx)),
            Loaded::Ready(threads) if threads.is_empty() => {
                out.push(note(cx.text("chat.thread.noOpen"), cx));
            }
            Loaded::Ready(threads) => {
                out.extend(threads.iter().map(|root| self.thread_row(room, root, cx)));
            }
        }
        let all = room.id.clone();
        let all = side_row(SharedString::from(format!("threads of {all}")), false, cx)
            .pl(px(NAMES))
            .text_size(px(12.))
            .child(div().opacity(0.86).child(cx.text("chat.thread.viewAll")))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.browse_threads(&all, window, cx);
            }))
            .named(format!("all-threads {}", room.name(cx)));
        out.push(all.into_any_element());
        out
    }
    fn thread_row(&self, room: &Room, root: &Post, cx: &Context<Self>) -> AnyElement {
        let place = RoomPlace {
            thread: Some(root.id.clone()),
            ..RoomPlace::of(&room.id)
        };
        let replies = root.replies.as_ref();
        let followed = replies.is_some_and(|replies| replies.following == Some(true));
        let unread = replies.and_then(|replies| replies.unread).unwrap_or(0);
        let here = self
            .thread
            .as_ref()
            .is_some_and(|(open, _)| *open == root.id);
        let hidden = room.blocks(&root.sender.id);
        let title = if hidden {
            cx.text("chat.dm.hiddenPost")
        } else {
            root.line(cx)
        };
        let icon = if followed { "star" } else { "chat_bubble" };
        // Its icon stands under the middle of the conversation's face, and its words under the name.
        side_row(SharedString::from(format!("thread {}", root.id)), here, cx)
            .pl(px(NAMES - 24.))
            .gap(px(10.))
            .text_size(px(13.))
            .child(symbol(icon).size(px(14.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(ows_ui::cut::cut(title.clone())),
            )
            .children(marks::new_in_side(unread, here, cx))
            .on_click(move |_, window, cx| {
                open(crate::place::Place::Room(place.clone()).route(), window, cx);
            })
            .named(format!("branch {title}"))
            .into_any_element()
    }
    /// The button that unfolds the threads of a conversation.
    fn unfold(&self, room: &Room, name: &str, cx: &Context<Self>) -> Option<AnyElement> {
        let has = room.has_threads == Some(true) && (room.is_space() || room.is_group());
        let unfolded = self.branches.read(cx).open.contains_key(&room.id);
        let label = cx.text_with("chat.thread.inRoom", &[("name", name.into())]);
        let icon = if unfolded {
            "keyboard_arrow_down"
        } else {
            "chevron_right"
        };
        let id = room.id.clone();
        has.then(|| {
            let button = SharedString::from(format!("unfold {id}"));
            let button = side_row_button(button, icon, label, self.is_open(&room.id), cx)
                .size(px(18.))
                .icon(symbol(icon).min_size(px(14.)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let id = id.clone();
                    this.branches
                        .update(cx, |branches, cx| branches.toggle(&id, cx));
                }))
                .named(format!("unfold {name}"));
            // In the margin before the face, as the arrow of a section stands before its name.
            let place = div().absolute().left(px(1.)).top(px((LINE - 18.) / 2.));
            place.child(button).into_any_element()
        })
    }

    fn room_row(&self, room: &Room, cx: &Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let name = room.name(cx);
        let bold = !room.muted() && room.is_unread();
        let route = RoomPlace::of(&room.id).route();
        let waiting = if room.muted() { 0 } else { room.unread };
        let is_open = self.is_open(&room.id);
        let id = SharedString::from(room.id.clone());
        let small = |icon: &str, why: &str| {
            let why = cx.text(why);
            div()
                .id(SharedString::from(format!("{icon} {id}")))
                .flex_none()
                .child(symbol(icon).size(px(14.)))
                .tooltip(move |window, cx| Tooltip::new(why.clone()).build(window, cx))
        };
        let me = &Workspace::of(cx).me.user.id;
        let gone = room.is_direct().then(|| room.other(me)).flatten();
        let gone = match gone.and_then(|person| person.state.as_deref()) {
            Some("erased") => Some("chat.deletedUser"),
            Some("departed") => Some("chat.formerMember"),
            _ => None,
        };
        // Something new only in threads is a dot that leads to them.
        let threads = (waiting == 0 && !room.muted() && room.thread_unread > 0).then(|| {
            let why = cx.text_with(
                "chat.unreadThreads",
                &[("count", room.thread_unread.into())],
            );
            let room = room.id.clone();
            div()
                .id(SharedString::from(format!("dot {id}")))
                .relative()
                .flex_none()
                .size(px(8.))
                .mr(px(4.))
                .rounded_full()
                .bg(if is_open {
                    paint.on_chrome_selected
                } else {
                    paint.on_chrome_container
                })
                .tooltip(move |window, cx| Tooltip::new(why.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.browse_threads(&room, window, cx);
                }))
                .named(format!("new-threads {name}"))
        });
        let ends = room.ephemeral.as_ref().map(|ephemeral| {
            let over = ephemeral.ended_at.is_some();
            let why = if over {
                "chat.ephemeral.endedBadge"
            } else {
                "chat.ephemeral.badge"
            };
            small("timer", why)
        });
        let new = marks::named(&room.id, waiting, room.mentions, cx);
        let new = new.or_else(|| {
            let new = marks::new_in_side(waiting, is_open, cx);
            new.map(IntoElement::into_any_element)
        });
        let draft = (!self.is_open(&room.id)).then_some(&self.book.read(cx).prepared);
        let draft = draft.and_then(|drafts| secretary::marker(room, drafts, cx));
        let huddle = room.huddle.clone().map(|call| {
            let join = cx.text_with(
                "chat.huddle.joinIn",
                &[("name", (&name.to_string()).into())],
            );
            side_row_button(
                SharedString::from(format!("huddle {id}")),
                "headphones",
                join,
                self.is_open(&room.id),
                cx,
            )
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                enter::join(&call, window, cx);
            })
            .named(format!("huddle {name}"))
        });
        let (menu, hint) = (room.id.clone(), room.id.clone());
        let pressed = move |this: &mut Self,
                            at: Point<Pixels>,
                            window: &mut Window,
                            cx: &mut Context<Self>| {
            this.room_menu(&menu, at, window, cx);
        };
        let dragged = Dragged {
            id: room.id.clone(),
            name: name.clone(),
        };
        let view = cx.entity().downgrade();
        let more = cx.text_with(
            "chat.sections.conversationActions",
            &[("name", (&name.to_string()).into())],
        );
        let more = side_row_button(
            SharedString::from(format!("more {id}")),
            "more_vert",
            more,
            self.is_open(&room.id),
            cx,
        )
        .on_click(
            cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                cx.stop_propagation();
                this.room_menu(&hint, event.position(), window, cx);
            }),
        )
        .named(format!("room-menu {name}"));
        let hidden = |more: AnyElement| {
            let more = div().flex_none().invisible().child(more);
            more.group_hover("room", |more| more.visible())
        };
        // What is new and what is quiet stands in one column at the right edge, and gives its place to the menu while
        // the mouse is on the row. Only the dot, which leads somewhere itself, keeps its place beside the menu.
        let (before, over) = if threads.is_some() {
            (Some(hidden(more.into_any_element())), None)
        } else {
            let more = hidden(more.into_any_element());
            let over = more.absolute().right(px(2.)).top(px((LINE - 28.) / 2.));
            (None, Some(over))
        };
        let states = ows_ui::parts::row()
            .flex_none()
            .gap(px(4.))
            .when(over.is_some(), |states| {
                states
                    .justify_end()
                    .min_w(px(20.))
                    .group_hover("room", |states| states.invisible())
            })
            .children(gone.map(|gone| {
                let words = div().text_size(px(11.)).line_height(px(16.));
                words.opacity(0.8).child(cx.text(gone))
            }))
            .children(
                room.pinned_at
                    .is_some()
                    .then(|| small("keep", "chat.pinned")),
            )
            .children(ends)
            .children(
                room.muted()
                    .then(|| small("notifications_off", "chat.notify.ignored")),
            )
            .children(
                (room.paused_until(cx).is_some() && !room.muted())
                    .then(|| small("notifications_paused", "chat.pauseNotifications")),
            )
            .children(new);
        side_row(id.clone(), is_open, cx)
            .group("room")
            .min_h(px(LINE))
            .pl(px(FACES))
            .children(self.unfold(room, &name, cx))
            .child(room_face(room, 24., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(bold, |name| name.font_weight(FontWeight::BOLD))
                    .when(room.muted(), |name| name.opacity(0.7))
                    .child(ows_ui::cut::cut(name.clone())),
            )
            .children(huddle)
            .children(draft)
            .children(before)
            .child(states)
            .children(threads)
            .children(over)
            .on_click(move |_, window, cx| open(route.clone(), window, cx))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    pressed(this, event.position, window, cx);
                }),
            )
            .on_drag(dragged, move |dragged, _, _, cx| {
                let _ = view.update(cx, |this, _| this.moves_section = false);
                cx.new(|_| dragged.clone())
            })
            .named(format!("room {name}"))
            .into_any_element()
    }
}
