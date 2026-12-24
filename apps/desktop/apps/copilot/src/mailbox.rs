//! A question about earlier mail of one mailbox. The answer is the words of a message, with the message they are from.
//! `#/copilot/mailbox/<address>` is about that mailbox, `#/copilot/mailbox` about the first one.

use gpui::{
    App, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Styled, Window,
    div, px,
};
use gpui_component::{
    Disableable,
    input::{Input, InputEvent, InputState},
};
use ows_api::{
    copilot::{MailAnswer, MailAnswerInput, MailAnswerOutput},
    mail::{MailboxList, MailboxListInput},
};
use ows_client::Api;
use ows_ui::{
    Named, Off, Paints, Route, Words,
    board::{Board, Body, Reading, Sheet, press, press_first, reading},
    cards::block,
    open,
    parts::{card, column, empty, field, quiet, row},
    pick::choice_button,
};

pub struct Mailbox {
    question: Entity<InputState>,
    /// The mailbox the person chose, or the address names.
    of: Option<String>,
    answer: Option<MailAnswerOutput>,
}

impl Mailbox {
    pub fn new(window: &mut Window, cx: &mut Context<Board<Self>>) -> Self {
        let question = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(&question, window, |board, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                ask(board, window, cx);
            }
        })
        .detach();
        Self {
            question,
            of: None,
            answer: None,
        }
    }
    /// The mailbox that is asked. One that is no longer there is not.
    fn asked<'a>(&self, all: &'a [String]) -> Option<&'a String> {
        let named = all.iter().find(|one| Some(*one) == self.of.as_ref());
        named.or(all.first())
    }
}

fn ask(board: &mut Board<Mailbox>, window: &mut Window, cx: &mut Context<Board<Mailbox>>) {
    let question = board.sheet.question.read(cx).value().trim().to_owned();
    let boxes = board.read.ready().map_or(&[][..], Vec::as_slice);
    let Some(mailbox) = board.sheet.asked(boxes).cloned() else {
        return;
    };
    if question.is_empty() || board.busy {
        return;
    }
    let input = MailAnswerInput {
        mailbox: mailbox.clone(),
        question,
    };
    board.sheet.answer = None;
    let work = move |api: &Api| api.call::<MailAnswer>(&input);
    board.act_then(window, cx, work, move |board, answer, _, _| {
        let source = answer.source.as_ref();
        let other = source.is_some_and(|source| source.mailbox != mailbox);
        board.sheet.answer = (!other).then_some(answer);
    });
}

impl Sheet for Mailbox {
    type Read = Vec<String>;

    fn read(&self, _: &Route, _: &App) -> Reading<Vec<String>> {
        reading(|api| {
            let all = api.call::<MailboxList>(&MailboxListInput {})?.mailboxes;
            let read = all.into_iter().filter(|one| one.rights.read != Some(false));
            Ok(read.map(|one| one.address).collect())
        })
    }
    fn title(&self, _: Option<&Vec<String>>, cx: &App) -> SharedString {
        cx.text("copilot.mail.history")
    }
    fn lead(&self, cx: &App) -> Option<SharedString> {
        Some(cx.text("copilot.mailbox.lead"))
    }
    fn went(board: &mut Board<Self>, _: &mut Window, cx: &mut Context<Board<Self>>) {
        let of = board.at.part(0).map(str::to_owned);
        if of.is_some() && board.sheet.of != of {
            board.sheet.of = of;
            board.sheet.answer = None;
            cx.notify();
        }
    }

    fn draw(
        board: &Board<Self>,
        read: &Vec<String>,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let sheet = &board.sheet;
        let Some(mailbox) = sheet.asked(read).cloned() else {
            let none = cx.text("copilot.mailbox.none");
            return Body::Parts(vec![empty("mail", none, None, cx).into_any_element()]);
        };
        let view = cx.entity();
        let boxes = read.iter().map(|one| (one.clone(), one.into())).collect();
        let boxes = (read.len() > 1).then(|| {
            let choose = choice_button("mailbox", &mailbox, boxes, move |one, _, cx| {
                view.update(cx, |board, cx| {
                    board.sheet.of = Some(one);
                    board.sheet.answer = None;
                    cx.notify();
                });
            });
            row().child(choose)
        });
        let given = [("mailbox", (&mailbox).into())];
        let label = cx.text_with("copilot.mail.historyQuestion", &given);
        let input = Input::new(&sheet.question)
            .aria_label(label.clone())
            .off(board.busy, cx);
        let send = press_first("ask-mailbox", "copilot.mail.historyAsk", cx)
            .loading(board.busy)
            .disabled(board.busy)
            .on_click(cx.listener(|board, _, window, cx| ask(board, window, cx)));
        let input = div().relative().w_full().child(input).named("question");
        let asked = column()
            .gap(px(12.))
            .children(boxes)
            .child(field(label, input, cx))
            .child(row().child(send));
        let searches = board
            .busy
            .then(|| quiet(cx.text("copilot.mail.historySearching"), cx));
        let answer = sheet.answer.as_ref().map(|answer| shown(answer, cx));
        let title = cx.text("copilot.mailbox.question");
        let part = block(title, None, vec![], cx)
            .child(asked)
            .children(searches)
            .children(answer);
        Body::Parts(vec![part.into_any_element()])
    }
}

fn shown(answer: &MailAnswerOutput, cx: &App) -> gpui::AnyElement {
    let (Some(words), Some(source)) = (&answer.excerpt, &answer.source) else {
        let none = quiet(cx.text("copilot.mail.historyNone"), cx);
        let none = div().relative().child(none).named("mail-nothing");
        return none.into_any_element();
    };
    let subject = match source.subject.is_empty() {
        true => cx.text("copilot.mail.historyUntitled"),
        false => SharedString::from(&source.subject),
    };
    let given = [("subject", (&*subject).into())];
    let label = cx.text_with("copilot.mail.historySource", &given);
    let to = Route::of(["mail", &source.mailbox, "all", &source.message]);
    let link = press("open-answer", "copilot.mail.historySource", cx)
        .label(label)
        .on_click(move |_, window, cx| open(to.clone(), window, cx));
    let words = div()
        .pl(px(12.))
        .border_l_2()
        .border_color(cx.paint().primary)
        .child(SharedString::from(words));
    card(cx)
        .relative()
        .p(px(14.))
        .gap(px(12.))
        .child(words)
        .child(row().child(link))
        .named("mail-answer")
        .into_any_element()
}
