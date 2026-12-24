//! The board of a conversation: the messages that were pinned, the links and files they lead to, and what else could
//! stand there.

use crate::{
    access, card, drive,
    message::sender_face,
    panel::{Panel, What},
    place::RoomPlace,
    text,
    wire::{FindPosts, Post, SendPost},
};
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window,
    div, prelude::*, px,
};
use gpui_component::button::ButtonVariants;
use ows_api::chat;
use ows_ui::{
    Calls, Named, Paints, When, Words, Workspace, kind, open, open_link,
    parts::{
        column, empty, glyph, icon_button, quiet, row, small_button, small_input, symbol, toast,
        toast_problem,
    },
};

pub struct Board {
    pins: Vec<chat::pin_list::Pin>,
    offers: Vec<Offer>,
}
/// A message with a file or a link that nobody put on the board yet, what to call it, and the kind of the file.
type Offer = (String, String, Option<String>);

impl Panel {
    pub fn read_board(&self, cx: &mut Context<Self>) {
        let conversation = self.room.id.clone();
        let encrypted = self.room.encrypted == Some(true);
        cx.work(
            move |api| {
                let input = chat::PinListInput {
                    conversation: conversation.clone(),
                };
                let pins = api.call::<chat::PinList>(&input)?.pins;
                let input = chat::FileListInput {
                    conversation: conversation.clone(),
                    before: None,
                    limit: Some(30),
                };
                let files = api.call::<chat::FileList>(&input).unwrap_or_default();
                let input = chat::MessageSearchInput {
                    conversation: Some(conversation),
                    r#type: Some("link".into()),
                    limit: Some(10),
                    ..Default::default()
                };
                let links = if encrypted {
                    vec![]
                } else {
                    let found = api.call::<FindPosts>(&input).unwrap_or_default();
                    found.results
                };
                let files = files.into_iter().filter(|one| one.file.state == "ok");
                let files = files.filter_map(|one| {
                    let kind = one.file.kind.unwrap_or_default();
                    Some((one.message, one.file.name?, Some(kind)))
                });
                let links = links
                    .into_iter()
                    .map(|post: Post| (post.id.clone(), post.message.text, None));
                let mut offers: Vec<Offer> = vec![];
                for offer in files.chain(links) {
                    let known = pins.iter().any(|pin| pin.message == offer.0);
                    let twice = offers.iter().any(|known| known.0 == offer.0);
                    if !known && !twice && !offer.1.is_empty() && offers.len() < 5 {
                        offers.push(offer);
                    }
                }
                Ok(Board { pins, offers })
            },
            |this, board, _| {
                if let What::Board(shown) = &mut this.what {
                    shown.take(board);
                }
            },
        );
    }

    pub fn board(&self, board: &Board, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let me = Workspace::of(cx).me.user.id.clone();
        let mine = self.room.people().iter().find(|person| person.id == me);
        let may_pin = mine.is_none_or(|person| person.external != Some(true));
        let title = |words: &str| {
            div()
                .px(px(16.))
                .pt(px(16.))
                .pb(px(4.))
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(paint.on_surface_variant)
                .child(cx.text(words))
        };
        let pins = board.pins.iter().map(|pin| {
            let place = RoomPlace::of(&self.room.id)
                .thread(pin.thread.as_deref())
                .message(&pin.message);
            let first = pin
                .files
                .as_ref()
                .and_then(|files| files.first()?.name.clone());
            let words = text::snippet(&pin.text, 160);
            let words = if words.is_empty() {
                first.unwrap_or_else(|| cx.text("chat.attachment").to_string())
            } else {
                words
            };
            let by_agent = pin
                .by_agent
                .is_some()
                .then(|| format!(" \u{b7} {}", cx.text("chat.pin.byAgent")));
            let at = format!(
                "{}{}",
                cx.clock().short(pin.pinned_at),
                by_agent.unwrap_or_default()
            );
            let takes_off = self.room.role.as_deref() == Some("manager") || pin.pinned_by == me;
            let off = takes_off.then(|| {
                let message = pin.message.clone();
                icon_button(
                    SharedString::from(format!("unpin {message}")),
                    "keep_off",
                    cx.text("chat.pin.unpin"),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    let input = chat::MessageUnpinInput {
                        conversation: Some(this.room.id.clone()),
                        message: message.clone(),
                    };
                    cx.call_in::<chat::MessageUnpin>(window, input, |this, answer, window, cx| {
                        this.changed(answer.map(|_| ()), window, cx);
                    });
                }))
                .named(format!("unpin {words}"))
            });
            row()
                .id(SharedString::from(pin.message.clone()))
                .relative()
                .w_full()
                .items_start()
                .gap(px(10.))
                .px(px(16.))
                .py(px(8.))
                .cursor_pointer()
                .hover(|line| line.bg(paint.state_hover))
                .child(sender_face(&pin.sender, 28., cx))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .truncate()
                                .child(ows_ui::cut::cut(pin.sender.name.clone())),
                        )
                        .child(div().line_clamp(3).text_ellipsis().child(words.clone()))
                        .children(pin.note.clone().map(|note| quiet(note, cx)))
                        .child(quiet(at, cx)),
                )
                .children(off)
                .on_click(move |_, window, cx| open(place.route(), window, cx))
                .named(format!("pin {words}"))
        });
        let pins: Vec<_> = pins.collect();
        let nothing = pins.is_empty().then(|| {
            let lead = Some(cx.text("chat.board.hint"));
            empty("keep", cx.text("chat.noPins"), lead, cx).h(px(180.))
        });
        let offers = board.offers.iter().map(|(message, words, kind)| {
            let message = message.clone();
            let sign = match kind {
                Some(kind) => kind::mark(kind::of(kind, words), 18., cx),
                None => symbol("link")
                    .size(px(18.))
                    .flex_none()
                    .text_color(paint.on_surface_variant)
                    .into_any_element(),
            };
            row()
                .id(SharedString::from(format!("offer {message}")))
                .relative()
                .gap(px(8.))
                .px(px(16.))
                .py(px(6.))
                .child(sign)
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .child(ows_ui::cut::cut(words.clone())),
                )
                .when(may_pin, |line| {
                    line.cursor_pointer()
                        .hover(|line| line.bg(paint.state_hover))
                        .child(
                            symbol("add")
                                .size(px(18.))
                                .text_color(paint.on_surface_variant),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.pin(message.clone(), false, window, cx)
                        }))
                })
                .named(format!("offer {words}"))
        });
        let offers: Vec<_> = offers.collect();
        let none = offers
            .is_empty()
            .then(|| quiet(cx.text("chat.board.empty"), cx).px(px(16.)));
        // What the pinned messages lead to, without the messages around it.
        let leads = board.pins.iter().flat_map(|pin| {
            let links = text::addresses(&pin.text)
                .into_iter()
                .map(|place| self.resource(pin, &pin.text[place], cx));
            let files = pin.files.iter().flatten();
            let files = files.map(|file| {
                let name = card::name_of(file, cx);
                let line = card::line(file, card::about(file, cx), cx);
                let line = line.named(format!("resource {name}"));
                line.into_any_element()
            });
            links.chain(files).collect::<Vec<_>>()
        });
        let leads: Vec<_> = leads.collect();
        let shares = may_pin && self.room.allows("post") && self.room.encrypted != Some(true);
        let from_drive = self.room.allows("shareFiles").then(|| {
            small_button("board-drive")
                .icon(glyph("folder_open"))
                .label(cx.text("chat.addFromDrive"))
                .on_click(cx.listener(|this, _, window, cx| this.ask_drive(window, cx)))
                .named("board-drive")
        });
        let again = self.unpinned.clone().map(|message| {
            let again = small_button("board-again")
                .label(cx.text("chat.board.retry"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.pin(message.clone(), true, window, cx);
                }));
            div()
                .px(px(16.))
                .pt(px(8.))
                .child(again.named("board-again"))
        });
        let add = shares.then(|| {
            let send = small_button("board-post")
                .primary()
                .label(cx.text("chat.board.post"));
            let send = send.on_click(cx.listener(|this, _, window, cx| this.share(window, cx)));
            column()
                .px(px(16.))
                .py(px(8.))
                .gap(px(6.))
                .child(quiet(cx.text("chat.board.disclose"), cx))
                .child(
                    div()
                        .relative()
                        .child(small_input(&self.link, cx))
                        .named("board-link"),
                )
                .child(
                    row()
                        .justify_end()
                        .gap(px(8.))
                        .children(from_drive)
                        .child(send.named("board-post")),
                )
        });
        let leads = (!leads.is_empty()).then(|| {
            column()
                .child(title("chat.board.resources"))
                .children(leads)
        });
        column()
            .children(again)
            .child(title("chat.pins"))
            .children(nothing)
            .children(pins)
            .children(leads)
            .child(title("chat.board.suggestions"))
            .children(none)
            .children(offers)
            .child(title("chat.board.add"))
            .children(add)
            .into_any_element()
    }
    /// A link of a pinned message, which opens where the link leads.
    fn resource(&self, pin: &chat::pin_list::Pin, link: &str, cx: &App) -> AnyElement {
        let opened = link.to_owned();
        row()
            .id(SharedString::from(format!(
                "resource {} {link}",
                pin.message
            )))
            .relative()
            .gap(px(10.))
            .px(px(16.))
            .py(px(6.))
            .cursor_pointer()
            .hover(|line| line.bg(cx.paint().state_hover))
            .child(
                symbol("link")
                    .size(px(20.))
                    .text_color(cx.paint().on_surface_variant),
            )
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_color(cx.paint().primary)
                    .child(ows_ui::cut::cut(link.to_owned())),
            )
            .on_click(move |_, window, cx| open_link(&opened, window, cx))
            .named(format!("resource {link}"))
            .into_any_element()
    }

    /// Pins a message. One that was `sent` for the board and could not be pinned is offered again.
    fn pin(&mut self, message: String, sent: bool, window: &mut Window, cx: &mut Context<Self>) {
        let input = chat::MessagePinInput {
            conversation: Some(self.room.id.clone()),
            message: message.clone(),
            ..Default::default()
        };
        cx.call_in::<chat::MessagePin>(window, input, move |this, answer, window, cx| {
            if sent {
                this.unpinned = answer.is_err().then_some(message);
            }
            this.changed(answer.map(|_| ()), window, cx);
        });
    }
    /// Sends the link to the conversation and puts it on the board.
    fn share(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let link = self.link.read(cx).value().trim().to_owned();
        if !(link.starts_with("https://") || link.starts_with("http://")) || link.len() < 10 {
            return toast(cx.text("chat.board.invalid"), window, cx);
        }
        self.link
            .update(cx, |input, cx| input.set_value("", window, cx));
        let input = chat::MessageSendInput {
            text: Some(link),
            ..Default::default()
        };
        self.post(input, window, cx);
    }
    /// Shares a file of Drive the same way, once it is settled who may open it.
    fn ask_drive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let chosen = move |file: &drive::File, window: &mut Window, cx: &mut App| {
            let files = vec![file.id.clone()];
            let _ = view.update(cx, |this, cx| {
                let input = chat::FileCheckInput {
                    conversation: this.room.id.clone(),
                    files: files.clone(),
                };
                cx.call_in::<chat::FileCheck>(window, input, move |this, answer, window, cx| {
                    let found = match answer {
                        Ok(found) => found,
                        Err(error) => return toast_problem(&error, window, cx),
                    };
                    let goes =
                        move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                            let input = chat::MessageSendInput {
                                files: Some(files.clone()),
                                ..Default::default()
                            };
                            this.post(input, window, cx);
                        };
                    let room = this.room.clone();
                    access::settle(found, &room, goes, this, window, cx);
                });
            });
        };
        drive::ask(false, chosen, window, cx);
    }
    /// Sends a message and pins it.
    fn post(&mut self, input: chat::MessageSendInput, window: &mut Window, cx: &mut Context<Self>) {
        let input = chat::MessageSendInput {
            conversation: self.room.id.clone(),
            ..input
        };
        cx.call_in::<SendPost>(window, input, |this, answer, window, cx| match answer {
            Ok(sent) => {
                this.pin(sent.id.clone(), true, window, cx);
            }
            Err(error) => this.changed(Err(error), window, cx),
        });
    }
}
