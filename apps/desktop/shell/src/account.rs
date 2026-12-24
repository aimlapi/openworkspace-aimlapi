//! The menu under the person's picture: who they are here, do not disturb, the settings, light or dark, help and
//! signing out. The page's is `AccountPanel` of `platform/client-core`.

use crate::{settings::Settings, shell::Appearance};
use gpui::{App, Entity, FontWeight, SharedString, Window, div, prelude::*, px};
use gpui_component::{
    button::{Button, ButtonCustomVariant, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use ows_ui::{
    Named, Paints, Route, When, Words, Workspace, open,
    parts::{column, menu_item, quiet as small, row, symbol},
    people::person,
    pieces,
    quiet::{self, Quiet},
    workspace::open_in_browser,
};

/// The person's picture on the bar, with a moon on it while nothing disturbs them.
pub fn account_button(own: &Entity<Settings>, cx: &mut App) -> impl IntoElement + use<> {
    let own = own.clone();
    let me = Workspace::of(cx).me.user.clone();
    let quiet = Quiet::of(cx);
    let until = quiet.read(cx).until(cx.clock());
    let paint = cx.paint();
    let label = match until {
        Some(_) => format!("{}, {}", me.name, cx.text("ui.quiet.on")),
        None => me.name.clone(),
    };
    let moon = until.map(|_| {
        row()
            .justify_center()
            .absolute()
            .right(px(-3.))
            .bottom(px(-3.))
            .size(px(14.))
            .rounded_full()
            .bg(paint.chrome)
            .text_color(paint.on_chrome)
            .child(symbol("bedtime").size(px(11.)))
            .named("quiet-moon")
    });
    let on = paint.on_chrome;
    let picture = person(&me.id, me.name, me.picture, 30., cx).square();
    div().relative().named("me").child(
        Button::new("me")
            .custom(
                ButtonCustomVariant::new(cx)
                    .foreground(on)
                    .hover(on.opacity(0.14))
                    .active(on.opacity(0.24)),
            )
            .size(px(36.))
            .p(px(3.))
            .rounded(px(8.))
            .accessibility_label(SharedString::from(label))
            .child(div().relative().child(picture).children(moon))
            .dropdown_menu_with_anchor(gpui::Anchor::BottomLeft, move |menu, _, cx| {
                // It may have been changed on another device.
                Quiet::of(cx).update(cx, |quiet, cx| quiet.read(cx));
                let menu = menu
                    .min_w(px(300.))
                    .item(PopupMenuItem::element(|_, cx| who(cx)).on_click(settings("account")))
                    .separator();
                let menu = if Workspace::of(cx).has("notifications") {
                    menu.item(
                        PopupMenuItem::element(|_, cx| disturb(cx))
                            .on_click(|_, window, cx| quiet::ask(window, cx)),
                    )
                } else {
                    menu
                };
                let own = own.clone();
                menu.item(
                    menu_item("account-settings", "settings", cx.text("shell.settings"))
                        .on_click(settings("look")),
                )
                .item(PopupMenuItem::element(|_, cx| modes(cx)))
                .separator()
                .item(
                    menu_item("account-help", "help", cx.text("shell.help"))
                        .on_click(|_, _, cx| open_in_browser(&Route::of(["help"]), cx)),
                )
                .separator()
                .item(
                    menu_item("account-leave", "logout", cx.text("shell.account.signOut"))
                        .on_click(move |_, window, cx| {
                            own.update(cx, |own, cx| own.sign_out(window, cx));
                        }),
                )
            }),
    )
}

fn settings(part: &'static str) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| open(Route::of(["settings", part]), window, cx)
}

/// Light, dark, or as the system is. The menu stays open, so that both can be looked at.
fn modes(cx: &mut App) -> impl IntoElement + use<> {
    let kept = Appearance::kept(&Workspace::of(cx).store).dark;
    let modes = [
        ("shell.look.system", "computer", None),
        ("shell.look.light", "light_mode", Some(false)),
        ("shell.look.dark", "dark_mode", Some(true)),
    ];
    pieces::segments(cx)
        .w_full()
        .my(px(4.))
        .children(modes.map(|(label, icon, dark)| {
            let words = cx.text(label);
            pieces::segment(label, "", kept == dark, cx)
                .flex_1()
                .justify_center()
                .aria_label(words.clone())
                .child(symbol(icon).size(px(16.)))
                .child(words)
                .named(format!("account {label}"))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    let store = Workspace::of(cx).store.clone();
                    let mut look = Appearance::kept(&store);
                    look.dark = dark;
                    look.keep(&store);
                    look.apply(cx);
                    cx.refresh_windows();
                })
        }))
}

/// What the person is in their organization, in words. A kind this version does not know is said by nobody.
fn standing(role: &str) -> Option<&'static str> {
    Some(match role {
        "owner" => "shell.account.role.owner",
        "admin" => "shell.account.role.admin",
        "member" => "shell.account.role.member",
        "guest" => "shell.account.role.guest",
        _ => return None,
    })
}

/// Who is signed in, and where, on a card of the palette's color. It leads to the account.
fn who(cx: &mut App) -> impl IntoElement + use<> {
    let me = Workspace::of(cx).me.clone();
    let paint = cx.paint();
    let place = me.workspace.map(|here| {
        let standing = standing(&here.role).map(|role| {
            div()
                .flex_none()
                .px(px(6.))
                .rounded(px(4.))
                .bg(paint.primary.opacity(0.14))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(paint.on_surface)
                .child(cx.text(role))
        });
        row()
            .gap(px(6.))
            .child(symbol("domain").size(px(14.)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(ows_ui::cut::cut(here.name)),
            )
            .children(standing)
    });
    row()
        .relative()
        .w_full()
        .gap(px(12.))
        .p(px(10.))
        .my(px(2.))
        .rounded(px(8.))
        .bg(paint.primary.opacity(0.07))
        .child(person(
            &me.user.id,
            me.user.name.clone(),
            me.user.picture,
            48.,
            cx,
        ))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::BOLD)
                        .child(ows_ui::cut::cut(me.user.name)),
                )
                .children(me.user.email.map(|email| small(email, cx).truncate()))
                .children(place.map(|place| {
                    place
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(paint.on_surface_variant)
                })),
        )
        .named("account-person")
}

/// Whether anything disturbs the person now, and how long that still lasts.
fn disturb(cx: &mut App) -> impl IntoElement + use<> {
    let quiet = Quiet::of(cx);
    let until = quiet.read(cx).until(cx.clock());
    let label = if until.is_some() {
        "ui.quiet.on"
    } else {
        "ui.quiet"
    };
    row()
        .relative()
        .w_full()
        .gap(px(10.))
        .child(symbol("bedtime").size(px(18.)))
        .child(div().flex_1().child(cx.text(label)))
        .children(until.map(|until| small(quiet::left(cx, until), cx)))
        .named(if until.is_some() {
            "account-quiet on"
        } else {
            "account-quiet"
        })
}
