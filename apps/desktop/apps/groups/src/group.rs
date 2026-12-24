//! A group that is open: its conversations, the messages that wait for a manager, its members, what it is, how its
//! mail reaches the person, and its settings.

use crate::{
    conversations::Conversations,
    list::{favor, join, leave, may_join, may_leave},
    members::Members,
    moderation::Moderation,
    settings,
    shared::*,
    spaces::Spaces,
};
use gpui::ScrollHandle;
use gpui_component::scroll::ScrollableElement;
use ows_api::organization::{GroupGet, GroupGetInput};
use ows_ui::cut::cut;
use ows_ui::pick::small_choice_button;
use ows_ui::pieces;

pub struct Detail {
    id: String,
    conversations: Entity<Conversations>,
    members: Entity<Members>,
    moderation: Entity<Moderation>,
    spaces: Entity<Spaces>,
    administers: bool,
    /// Where the strip of tabs is scrolled to, in a window that cuts it off.
    strip: ScrollHandle,
}

impl Detail {
    pub fn new(id: String, window: &mut Window, cx: &mut Context<Board<Self>>) -> Self {
        let seen = id.clone();
        // A group that cannot be marked as seen is none the less shown.
        cx.work(
            move |api| prefer(&api, &seen, |input| input.visit = Some(true)),
            |_, _, _| {},
        );
        crate::faces::read(vec![id.clone()], cx, |_, cx| cx.notify());
        let board = cx.weak_entity();
        let conversations = cx.new(|cx| Conversations::new(id.clone(), board, window, cx));
        let board = cx.weak_entity();
        let members = cx.new(|cx| Members::new(id.clone(), board, window, cx));
        let board = cx.weak_entity();
        let moderation = cx.new(|cx| Moderation::new(id.clone(), board, cx));
        let board = cx.weak_entity();
        let spaces = cx.new(|cx| Spaces::new(id.clone(), board, cx));
        Self {
            id,
            conversations,
            members,
            moderation,
            spaces,
            administers: Workspace::of(cx).me.administers(),
            strip: ScrollHandle::new(),
        }
    }
    /// The parts of the page: what the address calls them, and the ids of their names.
    fn tabs(&self, group: &Group) -> Vec<(&'static str, &'static str)> {
        let rights = Rights::new(group, self.administers);
        let mut tabs = vec![(
            "conversations",
            if group.settings.collaborative_inbox == Some(true) {
                "groups.app.tabInbox"
            } else {
                "groups.app.tabConversations"
            },
        )];
        if rights.manages && rights.reads {
            tabs.push(("moderation", "groups.app.tabModeration"));
        }
        tabs.push(("members", "groups.members"));
        tabs.push(("about", "groups.about"));
        if is_mailed(group) {
            tabs.push(("subscription", "groups.mySettings"));
        }
        if rights.manages {
            tabs.push(("settings", "groups.app.tabSettings"));
        }
        tabs
    }
    /// The tabs stand here and not in the page's own strip, which is over everything a page draws: what the group is
    /// belongs to its name, and so above them.
    fn draw_tabs(
        &self,
        group: &Group,
        open: &str,
        cx: &mut Context<Board<Self>>,
    ) -> impl IntoElement + use<> {
        let tabs = self.tabs(group).into_iter().map(|(tab, name)| {
            pieces::tab(tab, cx.text(name), tab == open, cx)
                .on_click(cx.listener(move |board, _, window, cx| {
                    board.turn_to(Route::of([tab]), window, cx);
                }))
                .named(format!("tab {tab}"))
        });
        let tabs: Vec<_> = tabs.collect();
        pieces::tabs(cx)
            .w_full()
            .track_scroll(&self.strip)
            .overflow_x_scroll()
            .children(tabs)
    }
}

impl Sheet for Detail {
    type Read = Group;
    const FOLLOWS: &'static [&'static str] = &["organization."];

    fn read(&self, _: &Route, _: &App) -> Reading<Group> {
        let id = self.id.clone();
        reading(move |api| api.call::<GroupGet>(&GroupGetInput { id }))
    }
    fn title(&self, read: Option<&Group>, _: &App) -> SharedString {
        read.map(|group| group.name.clone().into())
            .unwrap_or_default()
    }
    fn actions(_: &Board<Self>, group: &Group, cx: &mut Context<Board<Self>>) -> Parts {
        let favorite = preference(group).favorite == Some(true);
        let icon = if favorite { "star-fill" } else { "star" };
        let one = group.clone();
        let mut parts = vec![
            icon_button("favorite", icon, cx.text("groups.favorite"))
                .on_click(cx.listener(move |board, _, window, cx| {
                    favor(board, one.clone(), window, cx);
                }))
                .named("favorite")
                .into_any_element(),
        ];
        if group.has_pending_join_request == Some(true) {
            parts.push(chip_in(
                cx.text("groups.app.pendingRequest"),
                Tone::Look,
                cx,
            ));
        }
        if may_leave(group, cx) {
            let one = group.clone();
            // Seldom wanted, and no main action.
            let quiet = cx.paint().on_surface_variant;
            let button = press("leave", "groups.app.leave", cx).ghost();
            let button =
                button
                    .text_color(quiet)
                    .on_click(cx.listener(move |board, _, window, cx| {
                        leave(board, one.clone(), window, cx);
                    }));
            parts.push(button.into_any_element());
        }
        if may_join(group, cx) {
            let one = group.clone();
            let label = if group.settings.join_policy.as_deref() == Some("open") {
                "groups.app.join"
            } else {
                "groups.app.requestJoin"
            };
            parts.push(first("join", label, cx, move |board, window, cx| {
                join(board, one.clone(), window, cx);
            }));
        }
        parts
    }
    fn draw(
        board: &Board<Self>,
        group: &Group,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let sheet = &board.sheet;
        let tabs = sheet.tabs(group);
        let asked = board.at.part(0).unwrap_or_default();
        let open = tabs.iter().find(|(tab, _)| *tab == asked);
        let open = open.or(tabs.first()).map_or("", |(tab, _)| tab);
        let parts = |parts: Parts, cx: &App| {
            let page = pieces::page(sheet.width() + 32.).children(parts);
            div()
                .relative()
                .size_full()
                .bg(cx.paint().content)
                .child(div().size_full().overflow_y_scrollbar().child(page))
                .named("parts")
                .into_any_element()
        };
        let view = match open {
            "members" => sheet.members.clone().into_any_element(),
            "moderation" => sheet.moderation.clone().into_any_element(),
            "about" => parts(vec![draw_about(group, cx)], cx),
            "subscription" => parts(vec![draw_subscription(group, cx)], cx),
            "settings" => {
                let mut all: Parts = vec![];
                if group.department_id.is_none() {
                    all.push(sheet.spaces.clone().into_any_element());
                }
                all.extend(settings::draw(group, cx));
                parts(all, cx)
            }
            _ => sheet.conversations.clone().into_any_element(),
        };
        Body::Whole(
            column()
                .size_full()
                .child(draw_what(group, cx))
                .child(sheet.draw_tabs(group, open, cx))
                .child(div().flex_1().min_h_0().child(view))
                .into_any_element(),
        )
    }
    fn went(board: &mut Board<Self>, window: &mut Window, cx: &mut Context<Board<Self>>) {
        let topic = board.at.part(1).map(str::to_owned);
        if board.at.part(0) == Some("conversations") {
            let conversations = board.sheet.conversations.clone();
            conversations.update(cx, |list, cx| list.turn_to(topic, window, cx));
        }
        if board.at.get("add").is_some() {
            let members = board.sheet.members.clone();
            members.update(cx, |members, cx| members.ask_add(window, cx));
        }
        if let Some(space) = board.at.get("space").map(str::to_owned) {
            let spaces = board.sheet.spaces.clone();
            spaces.update(cx, |spaces, _| spaces.begin_with(space));
        }
    }
    fn again(&mut self, cx: &mut Context<Board<Self>>) {
        crate::faces::read(vec![self.id.clone()], cx, |_, cx| cx.notify());
        self.conversations.update(cx, |list, cx| list.again(cx));
        self.members.update(cx, |list, cx| list.again(cx));
        self.moderation.update(cx, |list, cx| list.again(cx));
    }
}

/// What the group is, over its tabs: its address, its words, and the person's part in it.
fn draw_what(group: &Group, cx: &App) -> AnyElement {
    let rights = Rights::of(group, cx);
    let words = [&group.email, &group.description];
    let words: Vec<_> = words.into_iter().flatten().cloned().collect();
    let role = group
        .my_role
        .as_ref()
        .map(|role| chip_in(cx.text(&format!("groups.role.{role}")), Tone::Plain, cx));
    let inbox = (group.settings.collaborative_inbox == Some(true))
        .then(|| chip_in(cx.text("groups.app.collaborativeBadge"), Tone::Plain, cx));
    let fixed = rights
        .fixed
        .then(|| quiet(cx.text("groups.managedMembers"), cx).truncate());
    row()
        .flex_none()
        .min_w_0()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(10.))
        .pb(px(2.))
        .child(portrait(group, 32., cx))
        .children((!words.is_empty()).then(|| {
            div()
                .min_w_0()
                .truncate()
                .text_color(cx.paint().on_surface_variant)
                .child(cut(words.join(" \u{b7} ")))
        }))
        .children(role)
        .children(inbox)
        .children(fixed)
        .into_any_element()
}
fn draw_about(group: &Group, cx: &App) -> AnyElement {
    let policy = |label: &str, prefix: &str, value: &Option<String>| {
        let value = value.as_deref().unwrap_or_default();
        (cx.text(label), cx.text(&format!("{prefix}{value}")))
    };
    let settings = &group.settings;
    let count = [("count", (group.member_count as i64).into())];
    let mut rows = vec![(
        cx.text("groups.members"),
        cx.text_with("groups.app.memberCount", &count),
    )];
    if let Some(joined) = group.joined_at {
        rows.push((cx.text("groups.joinDate"), day(joined, cx)));
    }
    if let Some(email) = &group.email {
        rows.push((cx.text("groups.address"), email.clone().into()));
    }
    if let Some(words) = &group.description {
        rows.push((cx.text("groups.description"), words.clone().into()));
    }
    rows.push(policy(
        "groups.settings.joinPolicy",
        "groups.joinPolicy.",
        &settings.join_policy,
    ));
    rows.push(policy(
        "groups.settings.postPolicy",
        "groups.postPolicy.",
        &settings.post_policy,
    ));
    rows.push(policy(
        "groups.settings.archiveVisibility",
        "groups.archiveVisibility.",
        &settings.archive_visibility,
    ));
    rows.push(policy(
        "groups.settings.moderationPolicy",
        "groups.moderationPolicy.",
        &settings.moderation_policy,
    ));
    block(cx.text("groups.groupDetails"), None, vec![], cx)
        .child(facts(rows, cx))
        .into_any_element()
}
fn draw_subscription(group: &Group, cx: &mut Context<Board<Detail>>) -> AnyElement {
    let now = subscription(group);
    let options = SUBSCRIPTIONS.map(|option| {
        (
            option.to_owned(),
            cx.text(&format!("groups.subscription.{option}")),
        )
    });
    let (board, id) = (cx.weak_entity(), group.id.clone());
    let choose = small_choice_button(
        "subscription",
        &now,
        options.into(),
        move |to, window, cx| {
            let id = id.clone();
            let _ = board.update(cx, |board, cx| {
                board.act("groups.saved", window, cx, move |api| {
                    prefer(api, &id, |input| input.subscription = Some(to))
                });
            });
        },
    );
    block(
        cx.text("groups.delivery"),
        Some(cx.text("groups.subscriptionHint")),
        vec![],
        cx,
    )
    .child(
        row()
            .justify_between()
            .child(cx.text("groups.subscription"))
            .child(choose),
    )
    .into_any_element()
}
