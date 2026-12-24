//! What the person was told: the list behind the bell, and the system's own notifications while the client is not in
//! front. The server decides who is told what, by the person's preferences; here is only how it is shown.

use gpui::{
    Anchor, Context, FontWeight, IntoElement, Render, Role, Subscription, SystemNotification,
    SystemNotificationResponse, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable, WindowExt, button::ButtonVariants, notification::Notification as Toast,
    scroll::ScrollableElement,
};
use ows_api::notifications::{
    AttentionDismiss, AttentionDismissInput, AttentionPreferencesGet, AttentionPreferencesGetInput,
    NotificationCount, NotificationCountInput, NotificationList, NotificationListInput,
    NotificationRead, NotificationReadInput, notification_list::Notification,
};
use ows_ui::{
    Calls, Loaded, Named, News, Paints, Route, When, Words, Workspace, open, open_link,
    parts::{
        column, empty, failed, icon_button, quiet, row, small_button, toast_problem, waiting_rows,
    },
    people::person,
    pieces,
    workspace::overs,
};

/// Whether this computer shows the system's notifications. People turn it off in the client's settings.
pub const CHOICE: &str = "systemNotifications";
const PAGE: i64 = 30;

pub struct Notices {
    pub unread: usize,
    /// Whether an app brings up what asks for attention by itself, so that no note comes up in the window as well.
    has_cards: bool,
    list: Loaded<Vec<Notification>>,
    next: Option<String>,
    only_unread: bool,
    _subscriptions: Vec<Subscription>,
}

impl Notices {
    pub fn new(has_cards: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hub = Workspace::hub(cx);
        let heard = cx.subscribe_in(
            &hub,
            window,
            |this, _, news: &News, window, cx| match news {
                News::Reread => this.read(cx),
                News::Event(event) if event.kind == "notifications.notification.created" => {
                    this.told(event.data["notification"].as_str(), window, cx)
                }
                News::Event(event) if event.kind == "notifications.notification.read" => {
                    this.read(cx)
                }
                _ => {}
            },
        );
        // A click on the system's own notification leads to what it is about.
        let handle = window.window_handle();
        let app: &mut gpui::App = cx;
        app.on_system_notification_response(move |response: SystemNotificationResponse, cx| {
            let _ = handle.update(cx, |_, window, cx| {
                window.activate_window();
                cx.activate(true);
                open_link(&response.tag.clone(), window, cx);
            });
        });
        let mut this = Self {
            unread: 0,
            has_cards,
            list: Loaded::Waiting,
            next: None,
            only_unread: false,
            _subscriptions: vec![heard],
        };
        this.read(cx);
        this
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        cx.read::<NotificationCount>("", NotificationCountInput::default(), |this, count, _| {
            if let Ok(count) = count {
                this.unread = count.unread as usize;
            }
        });
        let only_unread = self.only_unread;
        let input = NotificationListInput {
            limit: Some(PAGE),
            unread: only_unread.then_some(true),
            ..Default::default()
        };
        let name = if only_unread { "unread" } else { "" };
        cx.read::<NotificationList>(name, input, move |this, answer, _| {
            if this.only_unread != only_unread {
                return;
            }
            if let Ok(answer) = &answer {
                this.next = answer.next.clone();
            }
            this.list.take(answer.map(|answer| answer.notifications));
        });
    }

    fn more(&mut self, cx: &mut Context<Self>) {
        let Some(before) = self.next.take() else {
            return;
        };
        let only_unread = self.only_unread;
        let input = NotificationListInput {
            before: Some(before),
            limit: Some(PAGE),
            unread: only_unread.then_some(true),
            ..Default::default()
        };
        cx.call::<NotificationList>(input, move |this, answer, _| {
            if let (Ok(answer), Some(list)) = (answer, this.list.ready_mut())
                && this.only_unread == only_unread
            {
                this.next = answer.next;
                list.extend(answer.notifications);
            }
        });
    }

    /// Something new: it joins the list, and is shown where the person is.
    fn told(&mut self, id: Option<&str>, window: &Window, cx: &mut Context<Self>) {
        let id = id.map(str::to_owned);
        let input = NotificationListInput {
            limit: Some(PAGE),
            ..Default::default()
        };
        cx.call_in::<NotificationList>(window, input, move |this, answer, window, cx| {
            let Ok(answer) = answer else { return };
            this.unread = answer.unread as usize;
            let new = answer
                .notifications
                .iter()
                .find(|notice| Some(&notice.id) == id.as_ref());
            if let Some(notice) = new.filter(|notice| notice.read_at.is_none()) {
                this.show(notice.clone(), window, cx);
            }
            if !this.only_unread {
                this.next = answer.next;
                this.list = Loaded::Ready(answer.notifications);
            }
        });
    }

    /// Shows a new notification by the rules of a phone's: nothing that is only for information, and nothing while the
    /// person does not want to be disturbed or concentrates.
    fn show(&mut self, notice: Notification, window: &Window, cx: &mut Context<Self>) {
        let informs = notice.level.as_deref() == Some("P3");
        if informs && notice.kind.as_deref() != Some("notifications.test") {
            return;
        }
        let input = AttentionPreferencesGetInput::default();
        cx.call_in::<AttentionPreferencesGet>(window, input, move |this, answer, window, cx| {
            let now = cx.clock().now().timestamp().as_millisecond() as f64;
            let held = answer.is_ok_and(|wanted| {
                let until = [wanted.paused_until, wanted.focus_until];
                until.into_iter().flatten().any(|until| until > now)
            });
            if !held {
                show(&notice, this.has_cards, window, cx);
            }
        });
    }

    fn mark(
        &mut self,
        ids: Option<Vec<String>>,
        read: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        // Shown at once, and put right by the answer.
        let now = read.then(|| cx.clock().now().timestamp().as_millisecond());
        for notice in self.list.ready_mut().into_iter().flatten() {
            if ids.as_ref().is_none_or(|ids| ids.contains(&notice.id)) {
                notice.read_at = now;
            }
        }
        let input = NotificationReadInput {
            all: ids.is_none().then_some(true),
            ids,
            read: Some(read),
        };
        cx.call_in::<NotificationRead>(window, input, |this, answer, window, cx| {
            if let Err(error) = answer {
                toast_problem(&error, window, cx);
            }
            this.read(cx);
        });
        cx.notify();
    }

    /// Puts one aside. It is under "Dismissed" on the page of the notices, and comes back from there.
    fn dismiss(&mut self, id: String, window: &Window, cx: &mut Context<Self>) {
        if let Some(list) = self.list.ready_mut() {
            list.retain(|notice| notice.id != id);
        }
        let input = AttentionDismissInput { id };
        cx.call_in::<AttentionDismiss>(window, input, |this, answer, window, cx| {
            if let Err(error) = answer {
                toast_problem(&error, window, cx);
            }
            this.read(cx);
        });
        cx.notify();
    }

    fn entry(&self, notice: &Notification, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let paint = cx.paint();
        let new = notice.read_at.is_none();
        let actor = notice.actor.clone();
        let (id, link) = (notice.id.clone(), notice.link.clone());
        let group = format!("notice {id}");
        // What it told of may be gone, and then it leads nowhere.
        let leads = link.is_some();
        // Only what is not settled yet can be put aside.
        let waits = matches!(
            notice.state.as_deref(),
            Some("new" | "presented" | "seen" | "snoozed")
        );
        let (read_id, own_id) = (id.clone(), id.clone());
        row()
            .id(gpui::ElementId::Name(group.clone().into()))
            .group(group.clone())
            .role(Role::Button)
            .aria_label(notice.title.clone())
            .relative()
            .items_start()
            .gap(px(10.))
            .pl(px(12.))
            .pr(px(16.))
            .py(px(10.))
            .border_b_1()
            .border_color(paint.divider_soft)
            .when(leads || new, |row| row.cursor_pointer())
            .hover(|row| row.bg(paint.state_hover))
            .child(
                div()
                    .flex_none()
                    .mt(px(14.))
                    .size(px(8.))
                    .rounded_full()
                    .when(new, |dot| dot.bg(paint.primary)),
            )
            .child(match actor {
                Some(actor) => person(&actor.id, actor.name, actor.picture, 36., cx)
                    .square()
                    .into_any_element(),
                None => {
                    let ink = pieces::app_color(&notice.app);
                    pieces::soft_tile(icon_of(&notice.app), ink, 36., cx).into_any_element()
                }
            })
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .when(new, |title| title.font_weight(FontWeight::MEDIUM))
                            .child(notice.title.clone()),
                    )
                    .children(notice.body.clone().map(|body| {
                        div()
                            .line_clamp(2)
                            .text_size(px(13.))
                            .text_color(paint.on_surface_variant)
                            .child(body)
                    }))
                    .child(quiet(cx.short(notice.at), cx)),
            )
            .child(
                row()
                    .absolute()
                    .top(px(6.))
                    .right(px(10.))
                    .rounded(px(6.))
                    .bg(paint.surface)
                    .invisible()
                    .group_hover(group, |actions| actions.visible())
                    .child({
                        let label = if new {
                            "shell.notices.read"
                        } else {
                            "shell.notices.unread"
                        };
                        icon_button("read", if new { "check" } else { "mail" }, cx.text(label))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.mark(Some(vec![read_id.clone()]), new, window, cx);
                            }))
                    })
                    .children(waits.then(|| {
                        icon_button("dismiss", "close", cx.text("shell.notices.dismiss")).on_click(
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.dismiss(own_id.clone(), window, cx);
                            }),
                        )
                    })),
            )
            .named(format!(
                "{} {}",
                if leads { "notice" } else { "told" },
                notice.id
            ))
            .on_click(cx.listener(move |this, _, window, cx| {
                if new {
                    this.mark(Some(vec![id.clone()]), true, window, cx);
                }
                if let Some(link) = &link {
                    open_link(link, window, cx);
                }
            }))
    }
}

/// The icon of the app that tells something no person did.
fn icon_of(app: &str) -> &'static str {
    match app {
        "chat" => "chat",
        "mail" => "mail",
        "calendar" => "calendar_month",
        "approvals" => "approval",
        "forms" => "list_alt",
        "drive" | "files" | "office" => "folder",
        "sites" => "web",
        "meet" => "videocam",
        "automation" | "flows" => "account_tree",
        "knowledge" => "menu_book",
        "copilot" | "models" => "smart_toy",
        "todos" | "tasks" => "task_alt",
        "projects" => "checklist",
        "identity" | "admin" => "admin_panel_settings",
        "organization" | "groups" => "group",
        _ => "notifications",
    }
}

/// Whether what is told of is open in front of the person already: the same place, or the conversation a message of it
/// is in.
fn is_open(link: &Route, at: &Route) -> bool {
    let conversation = |route: &Route| match &route.path[..] {
        [chat, sort, id, ..] if chat == "chat" && sort == "c" => Some(id.clone()),
        _ => None,
    };
    match (conversation(link), conversation(at)) {
        (Some(told), Some(open)) => told == open,
        _ => link.path.len() > 1 && link.path == at.path,
    }
}

/// Shows a new notification: the system's own while the person is elsewhere, and a note in the window otherwise.
fn show(notice: &Notification, has_cards: bool, window: &mut Window, cx: &mut gpui::App) {
    let link = notice.link.clone().unwrap_or_default();
    if window.is_window_active() {
        // A call that rings is there already, over whichever app is open and with its answer. One that was missed is not
        // urgent, and is told as everything else. Where there are cards, a card says it.
        let rings = notice.category == "call" && notice.urgency == "high" && !overs().is_empty();
        let address = Workspace::of(cx).api.address().to_string();
        let place = Route::parse(&link, &address);
        let open = Workspace::at(cx).zip(place);
        if rings || has_cards || open.is_some_and(|(at, link)| is_open(&link, &at)) {
            return;
        }
        let title = notice.title.clone();
        // Under the bell: at the foot it would cover the button that sends what is being written.
        let toast = Toast::new()
            .placement(Anchor::TopRight)
            .title(title)
            .on_click(move |_, window, cx| open_link(&link, window, cx));
        let toast = match &notice.body {
            Some(body) => toast.message(body.clone()),
            None => toast,
        };
        return window.push_notification(toast, cx);
    }
    if Workspace::of(cx).store.choice(CHOICE).unwrap_or(true) {
        cx.show_system_notification(SystemNotification {
            tag: link.into(),
            title: notice.title.clone().into(),
            body: notice.body.clone().unwrap_or_default().into(),
            actions: vec![],
        });
    }
}

impl Render for Notices {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let filter =
            |id: &'static str, label: &str, unread: bool, this: &Self, cx: &mut Context<Self>| {
                pieces::segment(id, cx.text(label), this.only_unread == unread, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.only_unread = unread;
                        this.list = Loaded::Waiting;
                        this.read(cx);
                        cx.notify();
                    }))
                    .named(id)
            };
        let all = filter("notices-all", "shell.notices.all", false, self, cx);
        let unread = filter("notices-unread", "shell.notices.onlyUnread", true, self, cx);
        let body = match &self.list {
            Loaded::Waiting => waiting_rows(5).into_any_element(),
            Loaded::Failed(error) => {
                failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
            }
            Loaded::Ready(list) if list.is_empty() => {
                empty("notifications", cx.text("shell.notices.none"), None, cx).into_any_element()
            }
            Loaded::Ready(list) => {
                let entries: Vec<_> = list
                    .iter()
                    .map(|notice| self.entry(notice, cx).into_any_element())
                    .collect();
                column()
                    .size_full()
                    .overflow_y_scrollbar()
                    .children(entries)
                    .when(self.next.is_some(), |list| {
                        list.child(
                            row().justify_center().p(px(8.)).child(
                                small_button("more")
                                    .ghost()
                                    .label(cx.text("shell.notices.more"))
                                    .on_click(cx.listener(|this, _, _, cx| this.more(cx))),
                            ),
                        )
                    })
                    .into_any_element()
            }
        };
        column()
            .w(px(420.))
            .h(px(600.))
            .rounded(px(8.))
            .overflow_hidden()
            .text_color(paint.on_surface)
            .child(
                row()
                    .flex_none()
                    .h(px(49.))
                    .px(px(16.))
                    .gap(px(6.))
                    .border_b_1()
                    .border_color(paint.outline_variant)
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(16.))
                            .font_weight(FontWeight::BOLD)
                            .child(cx.text("shell.notices")),
                    )
                    .child(pieces::segments(cx).child(all).child(unread))
                    .child(
                        icon_button("read-all", "done_all", cx.text("shell.notices.readAll"))
                            .disabled(self.unread == 0)
                            .named("read-all")
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.mark(None, true, window, cx)
                                }),
                            ),
                    ),
            )
            .child(div().flex_1().min_h_0().child(body))
            .child(
                row()
                    .flex_none()
                    .justify_center()
                    .p(px(8.))
                    .border_t_1()
                    .border_color(paint.outline_variant)
                    .child(
                        small_button("notices-page")
                            .ghost()
                            .label(cx.text("shell.notices.page"))
                            .on_click(|_, window, cx| {
                                open(Route::of(["notifications"]), window, cx);
                            })
                            .named("notices-page"),
                    ),
            )
            .named("notices")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_open_is_not_announced() {
        let route = |link: &str| Route::parse(link, "").expect("a place");
        let open = |link: &str, at: &str| is_open(&route(link), &route(at));
        // A message of the conversation that is read, whatever else of it is open.
        assert!(open("/#/chat/c/one/m/two", "#/chat/c/one"));
        assert!(open("/#/chat/c/one/m/two", "#/chat/c/one/t/three"));
        assert!(!open("/#/chat/c/one/m/two", "#/chat/c/other"));
        assert!(!open("/#/chat/c/one", "#/chat"));
        assert!(open("/#/tasks/item/one", "#/tasks/item/one"));
        assert!(!open("/#/tasks/item/one", "#/tasks/item/other"));
        // The first page of an app is no thing of its own.
        assert!(!open("/#/calendar?event=one", "#/calendar"));
    }
}
