//! Files put in order with the assistant's help. It proposes new folders, moves and labels; nothing is changed until
//! the person has looked at the plan and applies what they chose of it. `#/copilot/organize` is about My files,
//! `?folder=<id>` about a folder, and `?file=<id>`, once or more, about files.

use crate::frame::front;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Styled,
    Window, div, px,
};
use gpui_component::{
    Disableable,
    checkbox::Checkbox,
    input::{Textarea, TextareaState},
};
use ows_api::drive::{
    AiOrganizeApply, AiOrganizeApplyInput, AiOrganizeApplyOutput, AiOrganizePreview,
    AiOrganizePreviewInput, AiOrganizePreviewOutput, ai_organize_preview::Action,
};
use ows_client::Api;
use ows_ui::{
    Named, Off, Route, Words,
    board::{Board, Body, Reading, Sheet, press, press_first, reading},
    cards::{Tone, block, line, lines, note},
    markdown::markdown,
    parts::{Parts, column, quiet, row},
    texts::Given,
};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
struct Folder {
    name: String,
}

/// What is put in order.
#[derive(Clone, Default, PartialEq)]
struct Of {
    files: Vec<String>,
    folder: Option<String>,
}
impl Of {
    fn named(route: &Route) -> Self {
        let files = route.query.iter().filter(|(name, _)| name == "file");
        Self {
            files: files.map(|(_, id)| id.clone()).collect(),
            folder: route.get("folder").map(str::to_owned),
        }
    }
}

pub struct Organize {
    wishes: Entity<TextareaState>,
    of: Of,
    plan: Option<AiOrganizePreviewOutput>,
    /// The files of the plan the person agrees to.
    chosen: HashSet<String>,
    done: Option<AiOrganizeApplyOutput>,
}

impl Organize {
    pub fn new(window: &mut Window, cx: &mut Context<Board<Self>>) -> Self {
        let hint = cx.text("copilot.driveOrganize.instructionsPlaceholder");
        let wishes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder(hint)
        });
        Self {
            wishes,
            of: Of::default(),
            plan: None,
            chosen: HashSet::new(),
            done: None,
        }
    }
}

fn plan(board: &mut Board<Organize>, window: &mut Window, cx: &mut Context<Board<Organize>>) {
    let of = board.sheet.of.clone();
    let wishes = board.sheet.wishes.read(cx).value().trim().to_owned();
    let input = AiOrganizePreviewInput {
        // No folder at all stands for My files.
        folder_id: of.files.is_empty().then(|| of.folder.clone()),
        file_ids: (!of.files.is_empty()).then(|| of.files.clone()),
        instructions: (!wishes.is_empty()).then_some(wishes),
        ..Default::default()
    };
    (board.sheet.plan, board.sheet.done) = (None, None);
    let work = move |api: &Api| api.call::<AiOrganizePreview>(&input);
    board.act_then(window, cx, work, move |board, plan, _, _| {
        if board.sheet.of == of {
            let files = plan.actions.iter().map(|action| action.file_id.clone());
            board.sheet.chosen = files.collect();
            board.sheet.plan = Some(plan);
        }
    });
}

fn apply(board: &mut Board<Organize>, window: &mut Window, cx: &mut Context<Board<Organize>>) {
    let Some(plan) = &board.sheet.plan else {
        return;
    };
    let input = AiOrganizeApplyInput {
        plan_id: plan.plan_id.clone(),
        confirm: true,
        selected_file_ids: Some(board.sheet.chosen.iter().cloned().collect()),
    };
    let work = move |api: &Api| api.call::<AiOrganizeApply>(&input);
    board.act_then(window, cx, work, |board, done, _, _| {
        board.sheet.plan = None;
        board.sheet.done = Some(done);
    });
}

impl Sheet for Organize {
    /// The name of the folder, where it is about one.
    type Read = Option<String>;

    fn read(&self, at: &Route, _: &App) -> Reading<Option<String>> {
        let folder = Of::named(at).folder;
        reading(move |api| match folder {
            Some(id) => {
                let folder = api.get::<Folder>(&format!("/workspace-api/files/{id}"))?;
                Ok(Some(folder.name))
            }
            None => Ok(None),
        })
    }
    fn title(&self, _: Option<&Option<String>>, cx: &App) -> SharedString {
        cx.text("copilot.driveOrganize.title")
    }
    fn lead(&self, cx: &App) -> Option<SharedString> {
        Some(cx.text("copilot.organize.lead"))
    }
    fn went(board: &mut Board<Self>, _: &mut Window, cx: &mut Context<Board<Self>>) {
        let of = Of::named(&board.at);
        if board.sheet.of != of {
            board.sheet.of = of;
            (board.sheet.plan, board.sheet.done) = (None, None);
            cx.notify();
        }
    }
    fn actions(_: &Board<Self>, _: &Option<String>, _: &mut Context<Board<Self>>) -> Parts {
        vec![]
    }

    fn draw(
        board: &Board<Self>,
        folder: &Option<String>,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let sheet = &board.sheet;
        let about = match (sheet.of.files.len(), folder) {
            (0, folder) => {
                let own = cx.text("copilot.driveOrganize.myFiles");
                let name = folder.clone().map_or(own, SharedString::from);
                let given = [("name", Given::from(&*name))];
                cx.text_with("copilot.driveOrganize.scopeFolder", &given)
            }
            (count, _) => {
                let given = [("count", count.into())];
                cx.text_with("copilot.driveOrganize.scopeFiles", &given)
            }
        };
        let field = Textarea::new(&sheet.wishes)
            .aria_label(cx.text("copilot.driveOrganize.instructionsLabel"))
            .off(board.busy, cx);
        let planned = sheet.plan.is_some();
        let first = if planned { press } else { press_first };
        let look = first("preview-order", "copilot.driveOrganize.preview", cx)
            .loading(board.busy && !planned)
            .disabled(board.busy)
            .on_click(cx.listener(|board, _, window, cx| plan(board, window, cx)));
        let wishes = cx.text("copilot.driveOrganize.instructionsLabel");
        let mut parts: Vec<AnyElement> = vec![
            block(wishes, Some(about), vec![], cx)
                .child(div().relative().w_full().child(field).named("wishes"))
                .child(row().child(look))
                .into_any_element(),
        ];
        parts.extend(sheet.plan.as_ref().map(|plan| proposed(board, plan, cx)));
        if let Some(done) = &sheet.done {
            let given = [
                ("moved", done.moved.len().into()),
                ("folders", done.created_folders.len().into()),
                ("labeled", done.labeled.len().into()),
            ];
            let said = cx.text_with("copilot.driveOrganize.appliedSummary", &given);
            let said = note("check_circle", said, Tone::Good, cx);
            let left = skipped(done.skipped.len(), cx);
            let done = column().relative().gap(px(8.)).child(said).children(left);
            parts.push(done.named("ordered").into_any_element());
        }
        Body::Parts(parts)
    }
}

fn skipped(count: usize, cx: &App) -> Option<AnyElement> {
    let given = [("count", count.into())];
    let words = cx.text_with("copilot.driveOrganize.skippedCount", &given);
    (count > 0).then(|| quiet(words, cx).into_any_element())
}

/// What would happen to a file, and why.
fn what(action: &Action, cx: &App) -> SharedString {
    let folder = action.target_folder_name.as_ref().map(|folder| {
        let given = [("folder", folder.into())];
        cx.text_with("copilot.driveOrganize.moveTo", &given)
    });
    let label = action.label_name.as_ref().map(|label| {
        let given = [("label", label.into())];
        cx.text_with("copilot.driveOrganize.applyLabel", &given)
    });
    let all: Vec<_> = folder.into_iter().chain(label).collect();
    all.join(" \u{b7} ").into()
}

fn proposed(
    board: &Board<Organize>,
    plan: &AiOrganizePreviewOutput,
    cx: &mut Context<Board<Organize>>,
) -> AnyElement {
    let folders = plan.new_folders.iter().map(|folder| {
        let icon = Some(front("create_new_folder", cx));
        line(icon, &folder.name, [], vec![], cx).into_any_element()
    });
    let folders: Vec<_> = folders.collect();
    let folders = (!folders.is_empty()).then(|| {
        let title = quiet(cx.text("copilot.driveOrganize.newFolders"), cx);
        column().gap(px(8.)).child(title).child(lines(folders, cx))
    });
    let rows = plan.actions.iter().enumerate().map(|(at, action)| {
        let id = action.file_id.clone();
        let tick = Checkbox::new(("agree", at))
            .accessibility_label(action.file_name.clone())
            .checked(board.sheet.chosen.contains(&id))
            .disabled(board.busy)
            .on_click(cx.listener(move |board, on: &bool, _, cx| {
                match on {
                    true => board.sheet.chosen.insert(id.clone()),
                    false => board.sheet.chosen.remove(&id),
                };
                cx.notify();
            }));
        let under = [what(action, cx), SharedString::from(&action.reason)];
        let tick = div().relative().child(tick);
        let tick = tick.named(format!("agree {}", action.file_name));
        let tick = tick.into_any_element();
        line(Some(tick), &action.file_name, under, vec![], cx).into_any_element()
    });
    let rows: Vec<_> = rows.collect();
    let nothing = rows.is_empty();
    let rows = match nothing {
        true => quiet(cx.text("copilot.driveOrganize.noActions"), cx).into_any_element(),
        false => lines(rows, cx).into_any_element(),
    };
    let agree = press_first("apply-order", "copilot.driveOrganize.apply", cx)
        .loading(board.busy)
        .disabled(board.busy || board.sheet.chosen.is_empty())
        .on_click(cx.listener(|board, _, window, cx| apply(board, window, cx)));
    let no = press("drop-order", "copilot.driveOrganize.cancel", cx)
        .disabled(board.busy)
        .on_click(cx.listener(|board, _, _, cx| {
            board.sheet.plan = None;
            cx.notify();
        }));
    let title = cx.text("copilot.driveOrganize.previewCard");
    block(title, None, vec![], cx)
        .relative()
        .child(markdown("order-summary", plan.summary.clone(), cx))
        .children(folders)
        .child(rows)
        .children(skipped(plan.skipped.len(), cx))
        .child(
            row()
                .gap(px(8.))
                .children((!nothing).then_some(agree))
                .child(no),
        )
        .named("order")
        .into_any_element()
}
