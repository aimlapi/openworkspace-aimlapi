//! Where a meeting's minutes go once they are written, which its host decides: on the meeting's page and in the call.

use crate::page::parts::{section, switch_line, trouble};
use gpui::{
    App, Context, Div, EventEmitter, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, px,
};
use ows_api::{
    chat::{ConversationList, ConversationListInput, conversation_list::Conversation},
    meet::{
        MeetingUpdateInput,
        meeting_get::Meeting,
        meeting_update::{Conversation as Destination, PostMinutes},
    },
};
use ows_ui::{
    Calls, Loaded, Words, Workspace,
    parts::{column, field},
    pick::choice_button,
};

const SHARES: [(&str, &str); 2] = [
    ("viewer", "meet.afterMeeting.shareViewer"),
    ("editor", "meet.afterMeeting.shareEditor"),
];

/// What the host chose. Whoever shows this saves it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    Conversation(Option<String>),
    Post { review: bool, share: String },
}
impl Chosen {
    pub fn write(self, input: &mut MeetingUpdateInput) {
        match self {
            Self::Conversation(Some(id)) => {
                input.conversation = Some(Destination { id, thread: None });
            }
            Self::Conversation(None) => input.clear_conversation = Some(true),
            Self::Post { review, share } => {
                input.post_minutes = Some(PostMinutes {
                    review_before_post: Some(review),
                    share: Some(share),
                });
            }
        }
    }
}

pub struct After {
    meeting: Option<Meeting>,
    /// The conversations minutes can be posted to.
    conversations: Loaded<Vec<Conversation>>,
}
impl EventEmitter<Chosen> for After {}

/// What a conversation is called. A direct one has the names of its people.
fn name_of(conversation: &Conversation, cx: &App) -> SharedString {
    if let Some(name) = conversation.name.as_ref().filter(|name| !name.is_empty()) {
        return name.clone().into();
    }
    let me = &Workspace::of(cx).me.user.id;
    let people = conversation.people.as_ref();
    let people = people.or(conversation.avatar_people.as_ref());
    let others = people.into_iter().flatten().filter(|one| one.id != *me);
    let names: Vec<_> = others.map(|one| one.name.clone()).collect();
    if names.is_empty() {
        return cx.text("meet.detail.conversation");
    }
    names.join(&cx.text("meet.detail.comma")).into()
}

impl After {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut after = Self {
            meeting: None,
            conversations: Loaded::Waiting,
        };
        if Workspace::of(cx).has("chat") {
            after.read(cx);
        }
        after
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let input = ConversationListInput::default();
        cx.read::<ConversationList>("", input, |after, answer, _| {
            after.conversations.take(answer.map(|answer| {
                let whole = answer.into_iter().filter_map(ows_api::OrId::whole);
                whole.filter(|one| one.encrypted != Some(true)).collect()
            }));
        });
    }

    pub fn show(&mut self, meeting: &Meeting, cx: &mut Context<Self>) {
        self.meeting = Some(meeting.clone());
        cx.notify();
    }

    fn draw(&self, meeting: &Meeting, cx: &mut Context<Self>) -> Div {
        let post = meeting.post_minutes.clone().unwrap_or_default();
        // They are posted at once unless the host wants to see them first.
        let review = post.review_before_post == Some(true);
        let share = post.share.unwrap_or("viewer".into());
        let linked = meeting.conversation.as_ref().map(|one| one.id.clone());
        let mut choices = vec![(None, cx.text("meet.afterMeeting.noConversation"))];
        let known = self.conversations.ready().into_iter().flatten();
        choices.extend(known.map(|one| (Some(one.id.clone()), name_of(one, cx))));
        if linked.is_some() && !choices.iter().any(|(id, _)| *id == linked) {
            choices.push((linked.clone(), cx.text("meet.detail.conversation")));
        }
        let this = cx.entity();
        let to = choice_button("post-to", &linked, choices, move |choice, _, cx| {
            this.update(cx, |_, cx| cx.emit(Chosen::Conversation(choice)));
        });
        let failed = match &self.conversations {
            Loaded::Failed(error) => Some(trouble(cx.problem(error), cx)),
            _ => None,
        };
        let (kept, this) = (share.clone(), cx.entity());
        let shares = SHARES.map(|(choice, label)| (choice.to_owned(), cx.text(label)));
        let access = choice_button(
            "share-access",
            &share,
            shares.into(),
            move |share, _, cx| {
                this.update(cx, |_, cx| cx.emit(Chosen::Post { review, share }));
            },
        );
        column()
            .gap(px(12.))
            .child(section(cx.text("meet.afterMeeting.title")))
            .child(field(
                cx.text("meet.afterMeeting.conversation"),
                div().flex().child(to),
                cx,
            ))
            .children(failed)
            .child(switch_line(
                "review",
                cx.text("meet.afterMeeting.reviewBeforePost"),
                Some(cx.text("meet.afterMeeting.reviewHint")),
                review,
                cx.listener(move |_, on: &bool, _, cx| {
                    let share = kept.clone();
                    cx.emit(Chosen::Post { review: *on, share });
                }),
                cx,
            ))
            .child(field(
                cx.text("meet.afterMeeting.shareAccess"),
                div().flex().child(access),
                cx,
            ))
    }
}

impl Render for After {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let writes = Workspace::of(cx).has("chat") && Workspace::of(cx).has("minutes");
        let meeting = self.meeting.clone().filter(|it| writes && it.you == "host");
        div().children(meeting.map(|meeting| self.draw(&meeting, cx)))
    }
}
