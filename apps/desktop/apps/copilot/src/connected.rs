//! Which apps the assistant reads and works in, and which model answers the person.

use crate::own_model::{bound, reach};
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div,
};
use gpui_component::{
    Disableable,
    menu::{DropdownMenu as _, PopupMenuItem},
};
use ows_api::{
    copilot::{AppsStatus, AppsStatusInput, AppsStatusOutput},
    models::{
        KeyGet, KeyGetInput, KeyGetOutput, KeyList, KeyListInput, PersonalGet, PersonalGetInput,
        PersonalGetOutput, PersonalSet, PersonalSetInput, key_get::Provider, personal_set::Model,
    },
};
use ows_ui::{
    Named, Route, Words, Workspace,
    board::{Board, Body, Reading, Sheet, press, press_first, reading},
    cards::{Tone, block, line, lines, note, state},
    form::Form,
    open,
    parts::{Ask, quiet, row, toast_note},
    pick::small_choice_button,
    pieces::{app_color, soft_tile},
    workspace::open_in_browser,
};
use serde_json::json;

pub struct Connected;

impl Sheet for Connected {
    type Read = AppsStatusOutput;
    const FOLLOWS: &'static [&'static str] = &["automation.connector.", "workspace.module."];

    fn read(&self, _: &Route, _: &App) -> Reading<AppsStatusOutput> {
        reading(|api| api.call::<AppsStatus>(&AppsStatusInput::default()))
    }
    fn title(&self, _: Option<&AppsStatusOutput>, cx: &App) -> SharedString {
        cx.text("copilot.bp29.apps.title")
    }

    fn draw(
        _: &Board<Self>,
        read: &AppsStatusOutput,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let connected = read.apps.iter().filter(|app| app.connected);
        let rows = connected.map(|app| {
            let given = [("count", app.capabilities_count.into())];
            let actions = cx.text_with("copilot.own.actions", &given);
            let icon = match app.id.as_str() {
                "drive" => "folder",
                "office" => "description",
                "calendar" => "calendar_month",
                "mail" => "mail",
                "chat" => "forum",
                "contacts" => "contacts",
                "todos" => "task_alt",
                "sites" => "web",
                "projects" => "assignment",
                "knowledge" => "menu_book",
                "forms" => "list_alt",
                "approvals" => "approval",
                "automation" => "account_tree",
                _ => "apps",
            };
            let color = match app.id.as_str() {
                "todos" => "tasks",
                "automation" => "flows",
                "office" => "approvals",
                id => id,
            };
            let front = soft_tile(icon, app_color(color), 32., cx);
            line(
                Some(front.into_any_element()),
                &app.name,
                [actions],
                vec![],
                cx,
            )
            .into_any_element()
        });
        let rows: Vec<_> = rows.collect();
        let title = [("count", rows.len().into())];
        let title = cx.text_with("copilot.bp29.apps.connected", &title);
        let private = &read.private_ai;
        let restricted =
            private.allowed_models_restricted || !private.private_data_kinds.is_empty();
        let (bound, hint) = match restricted {
            true => ("privateBoundary", "privateHint"),
            false => ("orgIsolated", "orgHint"),
        };
        let connectors = [
            ("crm", read.connectors.crm.into()),
            ("code", read.connectors.code.into()),
        ];
        let connectors = cx.text_with("copilot.bp29.apps.connectors", &connectors);
        let me = &Workspace::of(cx).me;
        let admin = me
            .workspace
            .as_ref()
            .is_some_and(|one| one.role == "owner" || one.role == "admin");
        let mut actions = vec![];
        if admin {
            let manage =
                press("manage-connectors", "copilot.own.manage", cx).on_click(|_, _, cx| {
                    open_in_browser(&Route::of(["admin", "p", "automation.connectors"]), cx);
                });
            actions.push(manage.into_any_element());
        }
        Body::Parts(vec![
            block(
                cx.text(&format!("copilot.bp29.apps.{bound}")),
                Some(cx.text(&format!("copilot.bp29.apps.{hint}"))),
                vec![],
                cx,
            )
            .into_any_element(),
            block(title, None, vec![], cx)
                .child(lines(rows, cx))
                .into_any_element(),
            block(
                cx.text("copilot.settings.connected.organizationTitle"),
                Some(connectors),
                actions,
                cx,
            )
            .into_any_element(),
        ])
    }
}

pub struct Models;

pub struct Served {
    personal: PersonalGetOutput,
    key: Option<KeyGetOutput>,
}

impl Sheet for Models {
    type Read = Served;
    const FOLLOWS: &'static [&'static str] = &["models."];

    fn read(&self, _: &Route, _: &App) -> Reading<Served> {
        reading(|api| {
            Ok(Served {
                personal: api.call::<PersonalGet>(&PersonalGetInput::default())?,
                key: api.call::<KeyGet>(&KeyGetInput::default()).ok(),
            })
        })
    }
    fn title(&self, _: Option<&Served>, cx: &App) -> SharedString {
        cx.text("copilot.keys.title")
    }

    fn draw(
        board: &Board<Self>,
        read: &Served,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let mut parts = vec![chosen(&read.personal, cx)];
        let key = read
            .key
            .as_ref()
            .filter(|key| key.mode != "off" || key.saved);
        parts.extend(key.map(|key| own_key(board, key, cx)));
        Body::Parts(parts)
    }
}

/// The model the organization offers that answers the person, and what each use is served by.
fn chosen(read: &PersonalGetOutput, cx: &mut Context<Board<Models>>) -> AnyElement {
    let own = read.model.as_ref();
    let own = own.map(|model| (model.connection.clone(), model.model.clone()));
    let mut choices = vec![(None, cx.text("copilot.keys.default"))];
    choices.extend(read.choices.iter().map(|choice| {
        let name = format!("{} \u{00b7} {}", choice.name, choice.connection_name);
        let model = (choice.connection.clone(), choice.model.clone());
        (Some(model), name.into())
    }));
    let (version, view) = (read.version, cx.entity());
    let choice = match read.allowed {
        true => small_choice_button("model", &own, choices, move |model, window, cx| {
            let input = PersonalSetInput {
                model: model.map(|(connection, model)| Model { connection, model }),
                expected_version: Some(version),
            };
            view.update(cx, |board, cx| {
                board.act("copilot.own.modelSaved", window, cx, move |api| {
                    api.call::<PersonalSet>(&input)
                });
            });
        })
        .into_any_element(),
        false => quiet(cx.text("copilot.read.locked"), cx).into_any_element(),
    };
    let uses = read.uses.iter().map(|one| {
        let served = one
            .serving
            .as_ref()
            .map(|model| SharedString::from(&model.model));
        let served = served.or_else(|| one.notice.as_ref().map(SharedString::from));
        let tone = if one.own { Tone::Good } else { Tone::Plain };
        let back = served.map(|served| state(served, tone, cx).into_any_element());
        line(None, &one.label, [], back.into_iter().collect(), cx).into_any_element()
    });
    let uses = lines(uses.collect(), cx);
    block(
        cx.text("copilot.keys.enterprise"),
        Some(cx.text("copilot.own.modelLead")),
        vec![choice],
        cx,
    )
    .child(uses)
    .into_any_element()
}

/// The person's own key: what it is good for, and a conversation with it.
fn own_key(
    board: &Board<Models>,
    key: &KeyGetOutput,
    cx: &mut Context<Board<Models>>,
) -> AnyElement {
    let mut actions = vec![];
    if key.saved {
        let clear = press("clear-key", "copilot.keys.clear", cx)
            .disabled(board.busy)
            .on_click(cx.listener(|board, _, window, cx| {
                let ask = (
                    cx.text("copilot.keys.clear"),
                    cx.text("copilot.own.clearKey.lead"),
                    cx.text("copilot.keys.clear"),
                );
                board.sure(ask, true, "copilot.own.keyRemoved", window, cx, |api| {
                    api.call_value("models.key.set", &json!({ "credential": null }))
                });
            }));
        actions.push(clear.into_any_element());
    }
    if key.mode != "off" && !key.providers.is_empty() {
        actions.push(enter_key(key, board.busy, cx));
    }
    let begin = (key.mode != "off" && key.active.is_some()).then(|| {
        let begin = press_first("begin-own-chat", "copilot.keys.start", cx)
            .on_click(|_, window, cx| open(Route::of(["agent", "own-model"]), window, cx));
        row().child(begin)
    });
    let title = cx.text("copilot.keys.personal");
    block(title, Some(reach(key, cx)), actions, cx)
        .children(bound(key, cx).map(|bound| div().child(bound)))
        .children(begin)
        .child(note("info", cx.text("copilot.keys.hint"), Tone::Plain, cx))
        .into_any_element()
}

/// Begins with whose key it is. A key is only ever asked for, and sent on, with that provider's name beside it.
fn enter_key(key: &KeyGetOutput, off: bool, cx: &mut Context<Board<Models>>) -> AnyElement {
    let button = press("enter-key", "copilot.own.enterKey", cx).disabled(off);
    let view = cx.entity();
    if let [only] = &key.providers[..] {
        let only = only.clone();
        let enter = cx.listener(move |board, _, window, cx| enter(board, &only, window, cx));
        return button.on_click(enter).into_any_element();
    }
    let providers = key.providers.clone();
    let menu = button
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| {
            providers.iter().fold(menu, |menu, one| {
                let (view, one) = (view.clone(), one.clone());
                let (shown, name) = (one.name.clone(), format!("provider {}", one.id));
                let item = PopupMenuItem::element(move |_, _| {
                    div().relative().child(shown.clone()).named(name.clone())
                });
                let item = item.accessibility_label(one.name.clone());
                menu.item(item.on_click(move |_, window, cx| {
                    view.update(cx, |board, cx| enter(board, &one, window, cx));
                }))
            })
        });
    menu.into_any_element()
}

/// Asks for the key. The service then says which models it has.
fn enter(
    board: &mut Board<Models>,
    provider: &Provider,
    window: &mut Window,
    cx: &mut Context<Board<Models>>,
) {
    let form = Form::new(window, cx, |form| {
        form.secret("key", "copilot.keys.personal").needed();
        form.note("copilot.keys.hint");
    });
    let words = Ask::new(provider.name.clone(), cx.text("copilot.keys.list"));
    let preset = provider.id.clone();
    board.ask_then(
        words,
        form,
        window,
        cx,
        move |api, given| {
            let key = given.text("key");
            let input = KeyListInput {
                preset: preset.clone(),
                key: key.clone(),
            };
            Ok((preset.clone(), key, api.call::<KeyList>(&input)?.models))
        },
        |board, (preset, key, models), window, cx| {
            if models.is_empty() {
                return toast_note(cx.text("copilot.keys.nothing"), window, cx);
            }
            choose(board, preset, key, models, window, cx);
        },
    );
}

/// Asks which of its models answers, and has the key tried and kept.
fn choose(
    board: &mut Board<Models>,
    preset: String,
    key: String,
    models: Vec<String>,
    window: &mut Window,
    cx: &mut Context<Board<Models>>,
) {
    let form = Form::new(window, cx, |form| {
        let first = models[0].clone();
        let models = models
            .into_iter()
            .map(|model| (model.clone(), model).into());
        form.one("model", "copilot.keys.choose", &first, models.collect());
        form.note("copilot.keys.hint");
    });
    let words = Ask::new(
        cx.text("copilot.keys.personal"),
        cx.text("copilot.keys.save"),
    );
    let said = "copilot.own.keySaved";
    board.ask(words, form, said, window, cx, move |api, given| {
        let model = given.text("model");
        let credential = json!({ "preset": &preset, "key": &key, "model": model });
        api.call_value("models.key.set", &json!({ "credential": credential }))
    });
}
