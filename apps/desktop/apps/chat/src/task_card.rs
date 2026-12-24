//! A task of the space, sent as a card to whom it concerns: they take it on, or keep it among their own tasks.

use crate::{
    frame::{card_of, foot},
    timeline::Timeline,
    wire::{self, Post},
};
use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, IntoElement, ParentElement, SharedString,
    Styled, Window, prelude::*, px,
};
use gpui_component::{Disableable, button::ButtonVariants};
use ows_api::{chat, todos};
use ows_client::Api;
use ows_ui::{
    Answer, Calls, Named, Paints, Route, When, Words, Workspace, open,
    parts::{icon_button, quiet, row, small_button, symbol},
    people,
};

/// The message that asks someone to look at a task: their name and the task's address, and nothing else.
pub fn message(
    room: &str,
    item: &str,
    person: &str,
    name: &str,
    workspace: &str,
) -> chat::MessageSendInput {
    let text = format!("@{name}");
    let at = |kind: &str, id: &str| serde_json::json!({ "workspace": workspace, "type": kind, "id": id });
    let mention = serde_json::json!({
        "ref": { "kind": "person", "id": person, "resource": at("chat.conversation", room) },
        "start": 0,
        "length": crate::text::units(&text),
    });
    let link =
        serde_json::json!({ "url": address(item).to_string(), "ref": at("todos.item", item) });
    chat::MessageSendInput {
        conversation: room.to_owned(),
        text: Some(text),
        mentions: Some(vec![wire::again(&mention)]),
        links: Some(vec![wire::again(&link)]),
        ..Default::default()
    }
}
fn address(item: &str) -> Route {
    Route::of(["tasks", "item", item])
}

/// What the button of a task does with it.
#[derive(Clone)]
struct Change {
    item: String,
    /// The message that shows it, which is the reason for the change.
    message: String,
    version: Option<i64>,
    accept: bool,
    follow: bool,
}
impl Change {
    fn listener(
        self,
        cx: &Context<Timeline>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let timeline = cx.weak_entity();
        move |_, window, cx| {
            let (change, message) = (self.clone(), self.message.clone());
            let _ = timeline.update(cx, |timeline, cx| {
                timeline.busy.insert(message.clone());
                cx.work_in(
                    window,
                    move |api| change.carry_out(&api),
                    move |timeline, answer, window, cx| {
                        timeline.acted(&message, answer, window, cx);
                    },
                );
                cx.notify();
            });
        }
    }
    fn carry_out(self, api: &Api) -> Answer<()> {
        if self.accept {
            let input = todos::ItemConfirmInput {
                item: self.item,
                expected_version: self.version,
                message: Some(self.message),
                ..Default::default()
            };
            return api.call::<todos::ItemConfirm>(&input).map(|_| ());
        }
        let input = todos::ItemFollowInput {
            item: self.item,
            following: self.follow,
            message: self.follow.then_some(self.message),
        };
        api.call::<todos::ItemFollow>(&input).map(|_| ())
    }
}

impl Timeline {
    /// The task a message is the card of.
    pub fn task_of<'a>(&self, post: &'a Post) -> Option<&'a chat::message_get::Card> {
        let [mention] = &post.mentions[..] else {
            return None;
        };
        let [link] = post.links.as_deref()? else {
            return None;
        };
        let whole = usize::try_from(mention.length) == Ok(crate::text::units(&post.text));
        let only = mention.r#ref.kind == "person" && mention.start == 0 && whole;
        let plain = post.quote.is_none() && post.forwarded.is_none() && post.files.is_empty();
        let list = link
            .details
            .as_ref()
            .and_then(|details| details["listId"].as_str());
        let here = list == Some(&format!("space:{}", self.room.id));
        let person = post.is_whole() && post.sender.kind == "person" && self.room.is_space();
        let task = link.r#ref.r#type == "todos.item" && link.kind.as_deref() == Some("task");
        (person && only && plain && here && task && link.state == "ok").then_some(link)
    }

    pub fn task_card(
        &self,
        post: &Post,
        task: &chat::message_get::Card,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let me = Workspace::of(cx).me.user.id.clone();
        let id = task.r#ref.id.clone();
        let title = task.name.clone().unwrap_or_default();
        let details = task.details.clone().unwrap_or_default();
        let holds = |name: &str| details[name] == true;
        let owner = task.owner.clone().unwrap_or_default();
        let waiting = details["state"] == "pending";
        let may_accept = holds("canConfirm");
        let mine = !waiting && (owner.is_caller || holds("following"));
        let may_add = if waiting {
            may_accept
        } else {
            !mine && holds("canFollow")
        };
        let version = details["version"].as_i64();
        let asked = &post.mentions[0].r#ref.id;
        let assignee = details["assignedTo"].as_str().unwrap_or(&owner.id);
        let name_of = |id: &str| {
            if id == me {
                cx.text("chat.you")
            } else {
                self.room.name_of(id, cx)
            }
        };
        let person = |id: &str| {
            let known = self.room.people().iter().find(|person| person.id == id);
            let picture = known.and_then(|person| person.picture.clone());
            people::person(id, name_of(id), picture, 16., cx).square()
        };
        // Who it was given to, named as in any message: with the face, and marked where that is oneself.
        let named = row()
            .gap(px(2.))
            .px(px(2.))
            .rounded(px(4.))
            .text_color(paint.primary)
            .font_weight(FontWeight::MEDIUM)
            .when(*asked == me, |named| named.bg(paint.secondary_container))
            .child(person(asked))
            .child(format!("@{}", self.room.name_of_all(asked, cx)));
        let other = (assignee != asked).then(|| {
            row()
                .gap(px(4.))
                .child(quiet(cx.text("chat.tasks.assignee"), cx))
                .child(person(assignee))
                .child(quiet(name_of(assignee), cx))
        });
        let due = details["due"]["date"]
            .as_str()
            .and_then(|day| day.parse().ok());
        let due = due.map(|day: jiff::civil::Date| {
            let time = details["due"]["time"].as_str().unwrap_or_default();
            let words = format!("{} {time}", cx.clock().date_of(day));
            row()
                .h(px(20.))
                .px(px(6.))
                .gap(px(4.))
                .rounded(px(4.))
                .bg(paint.surface_container)
                .child(
                    symbol("schedule")
                        .size(px(14.))
                        .text_color(paint.on_surface_variant),
                )
                .child(quiet(words.trim_end().to_owned(), cx))
        });
        let state = cx.text(if waiting {
            "chat.tasks.awaiting"
        } else if details["state"] == "done" {
            "chat.tasks.done"
        } else {
            "chat.tasks.openBadge"
        });
        let busy = self.busy.contains(&post.id);
        let change = Change {
            item: id.clone(),
            message: post.id.clone(),
            version: may_accept.then_some(version).flatten(),
            accept: may_accept,
            follow: !holds("following"),
        };
        let show = small_button(SharedString::from(format!("open-task {}", post.id)))
            .ghost()
            .ml(px(-10.))
            .label(cx.text("chat.task.open"));
        let route = address(&id);
        let show = show.on_click(move |_, window, cx| open(route.clone(), window, cx));
        let add = may_add.then(|| {
            small_button(SharedString::from(format!("add-task {}", post.id)))
                .primary()
                .label(cx.text("chat.tasks.addToMine"))
                .loading(busy)
                .disabled(busy)
                .on_click(change.clone().listener(cx))
                .named(format!("take {title}"))
        });
        let kept = mine.then(|| {
            let leave = (!owner.is_caller).then(|| {
                let id = SharedString::from(format!("leave-task {}", post.id));
                icon_button(id, "close", cx.text("chat.tasks.removeFromMine"))
                    .disabled(busy)
                    .on_click(change.listener(cx))
                    .named(format!("leave {title}"))
            });
            row()
                .gap(px(4.))
                .child(symbol("check").size(px(16.)).text_color(paint.success))
                .child(quiet(cx.text("chat.tasks.inMine"), cx))
                .children(leave)
        });
        let hint = may_accept.then(|| quiet(cx.text("chat.tasks.acceptHint"), cx));
        let about = row()
            .flex_wrap()
            .gap(px(8.))
            .mt(px(2.))
            .child(named)
            .children(other)
            .children(due);
        let show = show.named(format!("open {title}"));
        let actions = row().children(add).children(kept);
        let about = Some(about.into_any_element());
        card_of(
            ("check_circle", paint.primary),
            &title,
            about,
            Some(state),
            cx,
        )
        .children(hint)
        .child(foot(show, actions, cx))
        .named(format!("task-card {title}"))
        .into_any_element()
    }

    /// A task changed: its cards say so.
    pub fn task_changed(&mut self, item: &str, cx: &mut Context<Self>) {
        let of_it = |post: &&Post| {
            let mut links = post.links.iter().flatten();
            links.any(|link| link.r#ref.r#type == "todos.item" && link.r#ref.id == item)
        };
        let posts = self.root.iter().chain(self.posts());
        let ids: Vec<_> = posts.filter(of_it).map(|post| post.id.clone()).collect();
        for id in ids {
            self.read_one(&id, cx);
        }
    }
}
