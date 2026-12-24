//! What can be done about something another app told, right where it was told: answering an invitation, finishing a
//! task, answering a comment on a file.

use crate::{feeds::Marks, kinds::join};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::{Textarea, TextareaState},
};
use ows_api::{
    calendar::{EventGet, EventGetInput, EventRespond, EventRespondInput},
    notifications::notification_list::Notification,
    office::{
        CommentList, CommentListInput, CommentReply, CommentReplyInput, CommentResolve,
        CommentResolveInput,
    },
    todos::{ItemComplete, ItemCompleteInput, item_complete::Item},
};
use ows_client::Api;
use ows_ui::{
    Answer, Calls, Named, Paints, Route, Words, Workspace,
    drive::kind_symbol,
    fields::problem,
    open_link,
    parts::{column, quiet, row, symbol},
    route::encode,
};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;

/// The answers to an invitation, as the workspace and the person say them.
const REPLIES: [(&str, &str); 3] = [
    ("accepted", "chat.feed.accepted"),
    ("tentative", "chat.feed.tentative"),
    ("declined", "chat.feed.declined"),
];

/// What a notice is about, as it is now.
#[derive(Debug, PartialEq)]
enum About {
    Event {
        /// The person is asked whether they come.
        asked: bool,
        answer: Option<String>,
        join: Option<String>,
    },
    Task {
        title: String,
        done: bool,
        /// Nothing stands in the way of finishing it here.
        may_finish: bool,
    },
    File {
        name: String,
        kind: String,
        comment: Option<Comment>,
    },
}
#[derive(Clone, Debug, PartialEq)]
struct Comment {
    file: String,
    thread: String,
    id: String,
    text: String,
    resolved: bool,
    may_answer: bool,
}
enum Deed {
    Respond(&'static str),
    Finish,
    Reply(String),
    Resolve,
}

#[derive(Deserialize)]
struct File {
    name: String,
    kind: String,
}

/// The comment a link to a file points at.
fn comment_of(link: &str) -> Option<String> {
    let route = Route::parse(link, "")?;
    route.get("commentId").map(str::to_owned)
}

fn comment(api: &Api, file: &str, link: &str) -> Option<Comment> {
    let id = comment_of(link)?;
    let input = CommentListInput {
        id: file.to_owned(),
        comment_id: Some(id.clone()),
        ..Default::default()
    };
    let page = api.call::<CommentList>(&input).ok()?;
    let thread = page.threads.into_iter().next()?;
    let said = thread.comments.into_iter().find(|one| one.comment_id == id);
    Some(Comment {
        file: file.to_owned(),
        thread: thread.thread_id,
        text: said.map(|said| said.text).unwrap_or_default(),
        id,
        resolved: thread.resolved,
        may_answer: page.can_comment == Some(true),
    })
}

/// Reads what a notice is about. What the person cannot see any more has no answer.
fn read(api: &Api, notice: &Notification, me: &str) -> Option<About> {
    let resource = notice.resource.as_ref()?;
    let id = resource.id.clone();
    match resource.r#type.as_str() {
        "calendar.event" => {
            let event = api.call::<EventGet>(&EventGetInput { event: id }).ok()?;
            let mut answers = event.responses.into_iter().flatten();
            let mine = answers.find(|one| one.person == me && one.recurrence_id.is_none());
            // Whoever is asked to come more than once says in Calendar for which of the times.
            let asked = event.invited == Some(true)
                && event.recurrence.is_none()
                && notice.category == "invitation";
            (event.hidden != Some(true)).then_some(About::Event {
                asked,
                answer: mine.map(|mine| mine.response),
                join: event.conference_url,
            })
        }
        "todos.item" => {
            let task = api.call_value("todos.item.get", &json!({ "item": id }));
            let task: Item = serde_json::from_value(task.ok()?).ok()?;
            let ready = task.steps.done == task.steps.total;
            Some(About::Task {
                may_finish: task.state == "open" && task.access != "read" && ready,
                done: task.state == "done",
                title: task.title,
            })
        }
        "drive.file" if notice.decision != Some(true) => {
            let link = notice.link.as_deref()?;
            let path = format!("/workspace-api/files/{}", encode(&id));
            let file = api.get::<File>(&path).ok()?;
            Some(About::File {
                name: file.name,
                kind: file.kind,
                comment: comment(api, &id, link),
            })
        }
        _ => None,
    }
}

fn act(api: &Api, id: String, deed: &Deed, comment: Option<Comment>) -> Answer<()> {
    match (deed, comment) {
        (Deed::Respond(response), _) => {
            let input = EventRespondInput {
                event: Some(id),
                response: Some((*response).to_owned()),
                ..Default::default()
            };
            api.call::<EventRespond>(&input).map(drop)
        }
        (Deed::Finish, _) => {
            let input = ItemCompleteInput {
                item: id,
                ..Default::default()
            };
            api.call::<ItemComplete>(&input).map(drop)
        }
        (Deed::Reply(text), Some(comment)) => {
            let input = CommentReplyInput {
                id: comment.file,
                thread_id: comment.thread,
                reply_to_comment_id: Some(comment.id),
                text: Some(text.clone()),
                ..Default::default()
            };
            api.call::<CommentReply>(&input).map(drop)
        }
        (Deed::Resolve, Some(comment)) => {
            let input = CommentResolveInput {
                id: comment.file,
                thread_id: comment.thread,
            };
            api.call::<CommentResolve>(&input).map(drop)
        }
        (Deed::Reply(_) | Deed::Resolve, None) => Ok(()),
    }
}

/// The answers of the notices in a list, made once each is in sight.
pub type Kept = HashMap<String, Entity<Answers>>;

/// The answers of one notice, where it is about something that can be answered here.
pub fn of<V: 'static>(
    kept: &mut Kept,
    notice: &Notification,
    marks: &Marks,
    cx: &mut Context<V>,
) -> Option<Entity<Answers>> {
    let known = |resource: &ows_api::notifications::notification_list::Resource| {
        ["calendar.event", "todos.item", "drive.file"].contains(&resource.r#type.as_str())
    };
    let answers = notice.resource.as_ref().is_some_and(known);
    if !answers || notice.requires_detail_review == Some(true) {
        return None;
    }
    let make = || cx.new(|cx| Answers::new(notice.clone(), marks.clone(), cx));
    Some(kept.entry(notice.id.clone()).or_insert_with(make).clone())
}

pub struct Answers {
    notice: Notification,
    about: Option<About>,
    /// The answer that is being written to a comment.
    reply: Option<Entity<TextareaState>>,
    busy: bool,
    sent: bool,
    trouble: Option<SharedString>,
    marks: Marks,
}

impl Answers {
    fn new(notice: Notification, marks: Marks, cx: &mut Context<Self>) -> Self {
        let (about, me) = (notice.clone(), Workspace::of(cx).me.user.id.clone());
        cx.work(
            move |api| read(&api, &about, &me),
            |this, about, cx| {
                this.about = about;
                cx.notify();
            },
        );
        Self {
            notice,
            about: None,
            reply: None,
            busy: false,
            sent: false,
            trouble: None,
            marks,
        }
    }

    /// What the person answered already is not sent again.
    fn is_given(&self, deed: &Deed) -> bool {
        match (deed, &self.about) {
            (Deed::Respond(response), Some(About::Event { answer, .. })) => {
                answer.as_deref() == Some(*response)
            }
            _ => false,
        }
    }

    fn act(&mut self, deed: Deed, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_given(&deed) {
            return;
        }
        let Some(resource) = &self.notice.resource else {
            return;
        };
        if std::mem::replace(&mut self.busy, true) {
            return;
        }
        (self.sent, self.trouble) = (false, None);
        let id = resource.id.clone();
        let comment = match &self.about {
            Some(About::File { comment, .. }) => comment.clone(),
            _ => None,
        };
        let (notice, me) = (self.notice.clone(), Workspace::of(cx).me.user.id.clone());
        let replies = matches!(deed, Deed::Reply(_));
        cx.work_in(
            window,
            move |api| act(&api, id, &deed, comment).map(|()| read(&api, &notice, &me)),
            move |this, answer, window, cx| {
                this.busy = false;
                match answer {
                    Ok(about) => {
                        this.about = about;
                        this.reply = None;
                        this.sent = replies;
                        this.seen(window, cx);
                    }
                    Err(error) => this.trouble = Some(cx.problem(&error)),
                }
                cx.notify();
            },
        );
        cx.notify();
    }
    /// Whoever did something about a notice has read it.
    fn seen(&self, window: &mut Window, cx: &mut App) {
        if self.notice.read_at.is_none() {
            (self.marks)(self.notice.id.clone(), true, window, cx);
        }
    }

    /// The name of a part, which several notices in a list have.
    fn called(&self, part: &str) -> String {
        format!("{part} {}", self.notice.title)
    }

    fn button(
        &self,
        name: &'static str,
        label: &str,
        deed: impl Fn() -> Deed + 'static,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(name)
            .outline()
            .small()
            .label(cx.text(label))
            .disabled(self.busy)
            .on_click(cx.listener(move |this, _, window, cx| this.act(deed(), window, cx)))
    }

    fn file(
        &self,
        name: &str,
        kind: &str,
        comment: Option<&Comment>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let link = self.notice.link.clone().unwrap_or_default();
        let open = Button::new("open-file")
            .outline()
            .small()
            .icon(symbol(kind_symbol(kind)))
            .label(name.to_owned())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.seen(window, cx);
                open_link(&link, window, cx);
            }))
            .named(self.called("open-file"));
        let said = comment.filter(|comment| !comment.text.is_empty());
        let said = said.map(|comment| {
            div()
                .pl(px(10.))
                .border_l_2()
                .border_color(paint.outline_variant)
                .child(comment.text.clone())
        });
        let answers = comment.and_then(|comment| {
            if comment.resolved {
                return Some(quiet(cx.text("chat.feed.resolved"), cx).into_any_element());
            }
            comment.may_answer.then(|| self.reply_to_comment(cx))
        });
        column()
            .items_start()
            .gap(px(8.))
            .child(open)
            .children(said)
            .children(answers)
            .into_any_element()
    }

    fn reply_to_comment(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(field) = self.reply.clone() else {
            let reply = Button::new("reply")
                .outline()
                .small()
                .label(cx.text("chat.feed.reply"))
                .disabled(self.busy)
                .on_click(cx.listener(|this, _, window, cx| {
                    let field = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 8));
                    field.update(cx, |field, cx| field.focus(window, cx));
                    (this.reply, this.sent) = (Some(field), false);
                    cx.notify();
                }));
            let resolve = self.button("resolve", "chat.feed.resolve", || Deed::Resolve, cx);
            return row()
                .gap(px(6.))
                .child(reply.named(self.called("comment-reply")))
                .child(resolve.named(self.called("comment-resolve")))
                .into_any_element();
        };
        let empty = field.read(cx).value().trim().is_empty();
        let send = Button::new("send-reply")
            .primary()
            .small()
            .label(cx.text("chat.feed.reply"))
            .disabled(self.busy || empty)
            .on_click(cx.listener({
                let field = field.clone();
                move |this, _, window, cx| {
                    let text = field.read(cx).value().trim().to_owned();
                    this.act(Deed::Reply(text), window, cx);
                }
            }));
        let cancel = Button::new("cancel-reply")
            .ghost()
            .small()
            .label(cx.text("chat.cancel"))
            .disabled(self.busy)
            .on_click(cx.listener(|this, _, _, cx| {
                this.reply = None;
                cx.notify();
            }));
        let field = Textarea::new(&field)
            .aria_label(cx.text("chat.feed.reply"))
            .disabled(self.busy);
        column()
            .w_full()
            .gap(px(6.))
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(field)
                    .named("comment-field"),
            )
            .child(
                row()
                    .gap(px(6.))
                    .child(send.named("comment-send"))
                    .child(cancel.named("comment-cancel")),
            )
            .into_any_element()
    }
}

impl Render for Answers {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = match &self.about {
            None => return div().into_any_element(),
            Some(About::Event {
                asked,
                answer,
                join: link,
            }) => {
                let replies = REPLIES.iter().filter(|_| *asked).map(|(response, label)| {
                    let mine = answer.as_deref() == Some(*response);
                    self.button(response, label, || Deed::Respond(response), cx)
                        .when(mine, |button| button.primary())
                        .named(self.called(response))
                });
                let replies: Vec<_> = replies.collect();
                let id = format!("join {}", self.notice.id);
                let link = link.clone().map(|link| join(id, link, cx));
                if replies.is_empty() && link.is_none() {
                    return div().into_any_element();
                }
                row()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(replies)
                    .children(link)
                    .into_any_element()
            }
            Some(About::Task {
                title,
                done,
                may_finish,
            }) => {
                let finish = may_finish.then(|| {
                    self.button("finish", "chat.feed.complete", || Deed::Finish, cx)
                        .named(self.called("finish"))
                });
                let done = done.then(|| quiet(cx.text("chat.feed.completed"), cx));
                row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(title.clone())
                    .children(finish)
                    .children(done)
                    .into_any_element()
            }
            Some(About::File {
                name,
                kind,
                comment,
            }) => self.file(name, kind, comment.as_ref(), cx),
        };
        let sent = self
            .sent
            .then(|| quiet(cx.text("chat.feed.sent"), cx).named(self.called("reply-sent")));
        column()
            .id("answers")
            .w_full()
            .pt(px(6.))
            .gap(px(8.))
            // The card around it opens what it is about. A button here does what it says and no more.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(shown)
            .children(sent)
            .children(self.trouble.clone().map(|why| problem(why, cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::comment_of;

    #[test]
    fn a_link_names_the_comment_it_is_about() {
        let link = "#/sheet/f1?commentId=c%2F1";
        assert_eq!(comment_of(link).as_deref(), Some("c/1"));
        assert_eq!(comment_of("#/sheet/f1"), None);
    }
}
