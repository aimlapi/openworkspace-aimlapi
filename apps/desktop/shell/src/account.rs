//! The menu under the person's picture: who they are here, do not disturb, the settings, light or dark, help and
//! signing out. The page's is `AccountPanel` of `platform/client-core`.

use crate::{settings::Settings, shell::Appearance};
use gpui::{
    App, BoxShadow, Context, Entity, FontWeight, Pixels, Role, SharedString, div, prelude::*, px,
};
use gpui_component::{
    button::{Button, ButtonCustomVariant, ButtonVariants},
    popover::{Popover, PopoverState},
};
use ows_ui::{
    Named, Paints, Route, When, Words, Workspace, open,
    parts::{Pressed, column, quiet as small, row, symbol},
    people::person,
    pieces,
    quiet::{self, Quiet},
    workspace::open_in_browser,
};

/// How far the menu stands from the rail, whose places stay in sight.
const AWAY: f32 = 8.;

/// The person's picture at the foot of the rail, with a moon on it while nothing disturbs them. It is `wide` where the
/// person's name stands beside it.
pub fn account_button(
    own: &Entity<Settings>,
    administers: bool,
    wide: Option<Pixels>,
    rail: Pixels,
    cx: &mut App,
) -> impl IntoElement + use<> {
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
    let keys = own.read(cx).menu.clone();
    let size = if wide.is_some() { 26. } else { 30. };
    let picture = person(&me.id, me.name.clone(), me.picture, size, cx).square();
    let picture = div().relative().child(picture).children(moon);
    // It stands in the middle of the rail.
    let away = (rail - wide.unwrap_or(px(36.))) / 2. + px(AWAY);
    let button = Button::new("me")
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(on)
                .hover(on.opacity(0.14))
                .active(on.opacity(0.24)),
        )
        .h(px(36.))
        .w(wide.unwrap_or(px(36.)))
        .p(px(3.))
        .rounded(px(8.))
        .accessibility_label(SharedString::from(label))
        .child(match wide {
            None => picture,
            Some(wide) => row().w(wide - px(14.)).gap(px(8.)).child(picture).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .child(ows_ui::cut::cut(me.name)),
            ),
        });
    div().relative().named("me").child(
        Popover::new("me-menu")
            .anchor(gpui::Anchor::LeftCenter)
            .offset(away)
            .p(px(0.))
            .rounded(px(10.))
            // In the dark a shadow alone does not end it.
            .border_1()
            .border_color(cx.paint().outline_variant)
            .shadow(vec![
                BoxShadow::new(px(0.), px(8.), gpui::black().opacity(0.3)).blur_radius(px(32.)),
                BoxShadow::new(px(0.), px(1.), gpui::black().opacity(0.18)).blur_radius(px(4.)),
            ])
            .trigger(button)
            .track_focus(&keys)
            .on_open_change(|open, _, cx| {
                // It may have been changed on another device.
                if *open {
                    Quiet::of(cx).update(cx, |quiet, cx| quiet.read(cx));
                }
            })
            .content(move |_, _, cx| menu(&own, administers, cx)),
    )
}

/// What stands in the menu. The arrows go from line to line, as in every menu.
fn menu(
    own: &Entity<Settings>,
    administers: bool,
    cx: &mut Context<PopoverState>,
) -> impl IntoElement + use<> {
    let line = |id: &'static str, content: gpui::Div, cx: &App| {
        let paint = cx.paint();
        content
            .id(id)
            .role(Role::MenuItem)
            .relative()
            .h(px(36.))
            .px(px(10.))
            .gap(px(10.))
            .rounded(px(6.))
            .pressed(paint.focus_ring)
            .hover(|line| line.bg(paint.state_hover))
    };
    let plain = |icon: &str, label: &str, cx: &App| {
        row()
            .child(symbol(icon).size(px(18.)))
            .child(div().flex_1().child(cx.text(label)))
    };
    let own = own.clone();
    let keys = own.read(cx).menu.clone();
    let person = who(cx);
    let quiets = Workspace::of(cx).has("notifications").then(|| {
        let shown = disturb(cx);
        line("quiet", shown, cx).on_click(cx.listener(|menu, _, window, cx| {
            menu.dismiss(window, cx);
            quiet::ask(window, cx);
        }))
    });
    let look = line("settings", plain("settings", "shell.settings", cx), cx)
        .named("account-settings")
        .on_click(cx.listener(|menu, _, window, cx| {
            menu.dismiss(window, cx);
            open(Route::of(["settings", "look"]), window, cx);
        }));
    let away = |cx: &App| {
        symbol("open_in_new")
            .size(px(16.))
            .text_color(cx.paint().on_surface_variant)
    };
    // What is about the whole organization is done on its own page.
    let admin = administers.then(|| {
        let shown = plain("admin_panel_settings", "shell.admin", cx).child(away(cx));
        line("admin", shown, cx)
            .named("account-admin")
            .on_click(cx.listener(|menu, _, window, cx| {
                menu.dismiss(window, cx);
                open_in_browser(&Route::of(["admin"]), cx);
            }))
    });
    let help = line("help", plain("help", "shell.help", cx).child(away(cx)), cx)
        .named("account-help")
        .on_click(cx.listener(|menu, _, window, cx| {
            menu.dismiss(window, cx);
            open_in_browser(&Route::of(["help"]), cx);
        }));
    let leave = line("leave", plain("logout", "shell.account.signOut", cx), cx)
        .named("account-leave")
        .on_click(cx.listener(move |menu, _, window, cx| {
            menu.dismiss(window, cx);
            own.update(cx, |own, cx| own.sign_out(window, cx));
        }));
    let apart = div()
        .mx(px(10.))
        .my(px(8.))
        .h(px(1.))
        .bg(cx.paint().outline_variant);
    column()
        .id("account-menu")
        .role(Role::Menu)
        .track_focus(&keys)
        .w(px(300.))
        .p(px(8.))
        .on_key_down(|event, window, cx| match event.keystroke.key.as_str() {
            "down" => window.focus_next(cx),
            "up" => window.focus_prev(cx),
            _ => {}
        })
        .child(person)
        .child(div().h(px(8.)))
        .children(quiets)
        .child(look)
        .child(modes(cx))
        .child(apart)
        .children(admin)
        .child(help)
        .child(leave)
}

/// Light, dark, or as the system is. The menu stays open, so that both can be looked at.
fn modes(cx: &mut App) -> impl IntoElement + use<> {
    let kept = Appearance::kept(&Workspace::of(cx).store).dark;
    let modes = [
        ("shell.look.auto", "computer", None),
        ("shell.look.light", "light_mode", Some(false)),
        ("shell.look.dark", "dark_mode", Some(true)),
    ];
    pieces::segments(cx)
        .mx(px(10.))
        .mt(px(4.))
        .children(modes.map(|(label, icon, dark)| {
            let words = cx.text(label);
            pieces::segment(label, "", kept == dark, cx)
                // Each as wide as its words ask, with the same room around them.
                .flex_auto()
                .px(px(4.))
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
fn who(cx: &mut Context<PopoverState>) -> impl IntoElement + use<> {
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
        .id("person")
        .role(Role::MenuItem)
        .relative()
        .w_full()
        .gap(px(12.))
        .p(px(10.))
        .rounded(px(6.))
        .bg(paint.primary.opacity(0.07))
        .pressed(paint.focus_ring)
        .hover(|card| card.bg(paint.primary.opacity(0.12)))
        .on_click(cx.listener(|menu, _, window, cx| {
            menu.dismiss(window, cx);
            open(Route::of(["settings", "account"]), window, cx);
        }))
        .child(person(&me.user.id, me.user.name.clone(), me.user.picture, 48., cx).square())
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
fn disturb(cx: &mut App) -> gpui::Div {
    let quiet = Quiet::of(cx);
    let until = quiet.read(cx).until(cx.clock());
    let label = if until.is_some() {
        "ui.quiet.on"
    } else {
        "ui.quiet"
    };
    row()
        .relative()
        .child(symbol("bedtime").size(px(18.)))
        .child(div().flex_1().child(cx.text(label)))
        .child(match until {
            Some(until) => small(quiet::left(cx, until), cx),
            None => small(cx.text("shell.off"), cx),
        })
        // It opens a choice of how long.
        .child(
            symbol("chevron_right")
                .size(px(16.))
                .text_color(cx.paint().on_surface_variant),
        )
        .named(if until.is_some() {
            "account-quiet on"
        } else {
            "account-quiet"
        })
}
