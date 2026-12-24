//! The folder while it is synced: how things stand, what is asked, what moves, what is kept and what happened.

use crate::{
    begin::short,
    trouble::{asked, stands, what, why},
    view::SyncFolder,
};
use gpui::{AnyElement, App, Context, Div, FontWeight, Hsla, SharedString, div, prelude::*, px};
use gpui_component::{button::ButtonVariants, menu::DropdownMenu, progress::Progress};
use ows_sync::{
    known::What,
    remote::MINE,
    report::{Answer, Moving, Question, State, Trouble, Weight},
    run::Shown,
};
use ows_ui::{
    Named, Paints, Route, When, Words,
    cards::{Tone, block, lines, state},
    open,
    parts::{
        card, column, glyph, heading, icon_button, menu_item, quiet, row, small_button, symbol,
        tiny_button,
    },
    pieces::{app_color, soft_tile},
    when::size,
};

/// How many entries of a list are shown until the person wants all.
const FEW: usize = 6;
/// The tile at the head of a line.
const TILE: f32 = 32.;

/// A folder's tile, in the client's color for Drive.
pub(crate) fn folder_tile(icon: &str, cx: &App) -> Div {
    soft_tile(icon, app_color("drive"), TILE, cx)
}

impl SyncFolder {
    pub(crate) fn on(&self, shown: &Shown, cx: &mut Context<Self>) -> Div {
        let question = match &shown.status.state {
            State::Asking(question) => Some(self.question(question, cx)),
            _ => None,
        };
        column()
            .gap(px(16.))
            .children(question)
            .child(self.head(shown, cx))
            .children(self.troubles(Weight::Attention, shown, cx))
            .children(self.troubles(Weight::Waiting, shown, cx))
            .child(self.kept(shown, cx))
            .children(self.happened(shown, cx))
            .children(self.troubles(Weight::Told, shown, cx))
    }

    fn head(&self, shown: &Shown, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let (icon, title, lead) = stands(&shown.status, cx);
        let color = match &shown.status.state {
            State::Even if icon == "cloud_done" => paint.success,
            State::Looking | State::Working => paint.primary,
            State::Paused => paint.on_surface_variant,
            State::Stuck(_) | State::Broken => paint.error,
            _ => paint.warning,
        };
        let files = cx.text_with("sync.state.files", &[("count", shown.status.files.into())]);
        let where_it_is = format!("{files} \u{b7} {}", short(&shown.folder));
        card(cx)
            .child(
                row()
                    .p(px(16.))
                    .gap(px(12.))
                    .child(soft_tile(icon, color, 40., cx))
                    .child(
                        column()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(heading(title))
                            .children(lead.map(|lead| div().child(lead)))
                            .child(quiet(where_it_is, cx).truncate())
                            .named(format!("state {}", name(&shown.status.state))),
                    )
                    .child(self.acts(shown, cx)),
            )
            .when(!shown.status.moving.is_empty(), |card| {
                let moving = self.moving(&shown.status.moving, cx);
                card.child(
                    div()
                        .p(px(16.))
                        .border_t_1()
                        .border_color(paint.divider_soft)
                        .child(moving),
                )
            })
    }

    /// What can be done with the whole folder.
    fn acts(&self, shown: &Shown, cx: &mut Context<Self>) -> Div {
        let paused = shown.status.state == State::Paused;
        let stuck = matches!(shown.status.state, State::Stuck(_) | State::Broken);
        let folder = shown.folder.clone();
        row()
            .flex_none()
            .gap(px(8.))
            .child(
                small_button("open-folder")
                    .icon(glyph("folder_open"))
                    .label(cx.text("sync.openFolder"))
                    .named("open-folder")
                    .on_click(move |_, _, cx| cx.open_with_system(&folder)),
            )
            .child(if stuck {
                small_button("again")
                    .primary()
                    .icon(glyph("refresh"))
                    .label(cx.text("sync.tryAgain"))
                    .named("again")
                    .on_click(cx.listener(|this, _, _, cx| this.try_again(cx)))
            } else {
                small_button("pause")
                    .icon(glyph(if paused { "play_arrow" } else { "pause" }))
                    .label(cx.text(if paused { "sync.resume" } else { "sync.pause" }))
                    .named("pause")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some((sync, _)) = this.sync(cx) {
                            sync.pause(!paused);
                        }
                    }))
            })
            .child(self.menu(cx))
    }

    fn menu(&self, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        div()
            .relative()
            .child(
                icon_button("menu", "more_vert", cx.text("sync.menu")).dropdown_menu(
                    move |menu, _, cx| {
                        let (again, moved, stop) = (this.clone(), this.clone(), this.clone());
                        menu.item(
                            menu_item("look-again", "refresh", cx.text("sync.lookAgain"))
                                .on_click(move |_, _, cx| again.read(cx).try_again(cx)),
                        )
                        .item(
                            menu_item("moved", "drive_file_move", cx.text("sync.moved")).on_click(
                                move |_, window, cx| {
                                    moved.update(cx, |this, cx| this.moved(window, cx))
                                },
                            ),
                        )
                        .separator()
                        .item(
                            menu_item("stop", "close", cx.text("sync.stop")).on_click(
                                move |_, window, cx| {
                                    stop.update(cx, |this, cx| this.stop(window, cx))
                                },
                            ),
                        )
                    },
                ),
            )
            .named("menu")
    }

    fn question(&self, question: &Question, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let asked = asked(question, cx);
        let gone = *question == Question::FolderGone;
        let answers = asked.answers.into_iter().enumerate();
        let answers = answers.map(|(at, (answer, label))| {
            let id = if answer == Answer::Go { "go" } else { "back" };
            let button = small_button(id).label(label);
            // The one that removes nothing stands out.
            let button = if at == 0 && !gone {
                button.primary()
            } else {
                button
            };
            button
                .named(id)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.folder.read(cx).answer(answer);
                }))
        });
        let answers: Vec<_> = answers.collect();
        let more = asked.more + asked.some.len().saturating_sub(FEW);
        let some = asked.some.iter().take(FEW).map(|path| {
            row()
                .gap(px(8.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(paint.on_surface_variant)
                .child(symbol("draft").size(px(16.)).flex_none())
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(ows_ui::cut::cut(path.clone())),
                )
        });
        let some: Vec<_> = some.collect();
        card(cx)
            .relative()
            .flex_row()
            .items_start()
            .gap(px(12.))
            .p(px(16.))
            .border_color(paint.warning)
            .child(soft_tile("help", paint.warning, 40., cx))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.))
                    .child(heading(asked.title))
                    .child(asked.lead)
                    .when(!some.is_empty(), |asked| {
                        asked.child(column().gap(px(4.)).children(some))
                    })
                    .when(more > 0, |asked| {
                        let more = cx.text_with("sync.question.more", &[("count", more.into())]);
                        asked.child(quiet(more, cx))
                    })
                    .child(
                        row()
                            .flex_wrap()
                            .pt(px(4.))
                            .gap(px(8.))
                            .when(gone, |row| {
                                row.child(
                                    small_button("where")
                                        .primary()
                                        .label(cx.text("sync.answer.moved"))
                                        .named("where")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.moved(window, cx)
                                        })),
                                )
                            })
                            .children(answers)
                            .when(gone, |row| {
                                row.child(
                                    small_button("again")
                                        .label(cx.text("sync.tryAgain"))
                                        .named("again")
                                        .on_click(cx.listener(|this, _, _, cx| this.try_again(cx))),
                                )
                            }),
                    ),
            )
            .named("question")
    }

    fn moving(&self, moving: &[Moving], cx: &App) -> Div {
        column()
            .gap(px(12.))
            .children(moving.iter().enumerate().map(|(at, one)| {
                let said = if one.up {
                    "sync.moving.up"
                } else {
                    "sync.moving.down"
                };
                let label = cx.text_with(said, &[("name", one.name.as_str().into())]);
                let of = [
                    ("done", size(one.done as i64).into()),
                    ("size", size(one.size as i64).into()),
                ];
                let icon = symbol(if one.up { "upload" } else { "download" }).size(px(18.));
                column()
                    .relative()
                    .gap(px(6.))
                    .child(
                        row()
                            .gap(px(8.))
                            .child(icon.text_color(cx.paint().on_surface_variant))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(ows_ui::cut::cut(label.clone())),
                            )
                            .child(quiet(cx.text_with("sync.moving.of", &of), cx).flex_none()),
                    )
                    .child(
                        Progress::new(("moving", at))
                            .h(px(4.))
                            .color(cx.paint().primary)
                            .value(100. * one.done as f32 / one.size.max(1) as f32)
                            .accessibility_label(label),
                    )
                    .named(format!("moving {}", one.name))
            }))
    }

    /// A list that shows a few entries until the person wants all.
    fn few(
        &self,
        list: &'static str,
        title: SharedString,
        rows: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if rows.is_empty() {
            return None;
        }
        let count = rows.len();
        let more = count.saturating_sub(FEW);
        let all = more == 0 || self.whole.contains(&list);
        let rows: Vec<_> = rows
            .into_iter()
            .take(if all { count } else { FEW })
            .collect();
        let tone = if list == "attention" {
            Tone::Look
        } else {
            Tone::Plain
        };
        let count = state(count.to_string(), tone, cx).into_any_element();
        let card = block(title, None, vec![count], cx).child(lines(rows, cx));
        Some(card.when(!all, |card| {
            let more = cx.text_with("sync.question.more", &[("count", more.into())]);
            card.child(
                row().child(
                    small_button(SharedString::from(format!("all {list}")))
                        .label(more)
                        .dropdown_caret(true)
                        .named(format!("all {list}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.whole.push(list);
                            cx.notify();
                        })),
                ),
            )
        }))
    }

    fn troubles(&self, weight: Weight, shown: &Shown, cx: &mut Context<Self>) -> Option<Div> {
        let paint = cx.paint();
        let (list, title, icon, color) = match weight {
            Weight::Attention => ("attention", "sync.troubles", "error", paint.error),
            Weight::Waiting => (
                "waiting",
                "sync.troubles.waiting",
                "schedule",
                paint.warning,
            ),
            Weight::Told => (
                "told",
                "sync.troubles.told",
                "info",
                paint.on_surface_variant,
            ),
        };
        let troubles = shown.status.troubles.iter();
        let troubles = troubles.filter(|trouble| trouble.why.weight() == weight);
        let rows = troubles.enumerate().map(|(at, trouble)| {
            let show = self.show(trouble, shown, &format!("{list} {at}"), cx);
            line(
                (icon, color),
                &trouble.path,
                why(&trouble.why, cx),
                show,
                cx,
            )
        });
        let rows: Vec<_> = rows.collect();
        self.few(list, cx.text(title), rows, cx)
    }

    /// Leads to a file that did not go: here where it is here, and in Drive otherwise.
    fn show(&self, trouble: &Trouble, shown: &Shown, id: &str, cx: &App) -> Option<AnyElement> {
        let here = trouble
            .why
            .is_here()
            .then(|| shown.folder.join(&trouble.path));
        let there = trouble.id.clone();
        let button = tiny_button(SharedString::from(id.to_owned())).label(cx.text("sync.show"));
        let button = match (here, there) {
            (Some(path), _) => button.on_click(move |_, _, cx| cx.reveal_path(&path)),
            (None, Some(id)) => button
                .on_click(move |_, window, cx| open(Route::of(["file", id.as_str()]), window, cx)),
            (None, None) => return None,
        };
        Some(
            button
                .named(format!("show {}", trouble.path))
                .into_any_element(),
        )
    }

    fn happened(&self, shown: &Shown, cx: &mut Context<Self>) -> Option<Div> {
        let rows = shown.happened.iter().enumerate().map(|(at, one)| {
            let lead = format!(
                "{} \u{b7} {}",
                cx.clock().short(one.at_ms),
                what(one.what, cx)
            );
            let here = shown.folder.join(&one.name);
            let show = one.what.leaves_a_file().then(|| {
                tiny_button(("happened", at))
                    .label(cx.text("sync.show"))
                    .on_click(move |_, _, cx| cx.reveal_path(&here))
                    .into_any_element()
            });
            let look = (sign(one.what), cx.paint().on_surface_variant);
            line(look, &one.name, lead.into(), show, cx)
        });
        let rows: Vec<_> = rows.collect();
        self.few("happened", cx.text("sync.happened"), rows, cx)
    }

    fn kept(&self, shown: &Shown, cx: &mut Context<Self>) -> Div {
        let folders = shown.places.iter().map(|place| {
            let icon = if place.id == MINE {
                "hard_drive-fill"
            } else {
                "folder-fill"
            };
            row()
                .relative()
                .gap(px(12.))
                .py(px(8.))
                .child(folder_tile(icon, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(ows_ui::cut::cut(place.name.clone())),
                )
                .named(format!("kept {}", place.name))
                .into_any_element()
        });
        let folders = folders.collect();
        let choose = small_button("choose")
            .icon(glyph("checklist"))
            .label(cx.text("sync.choose"))
            .named("choose")
            .on_click(cx.listener(|this, _, window, cx| this.choose(window, cx)))
            .into_any_element();
        block(cx.text("sync.kept"), None, vec![choose], cx).child(lines(folders, cx))
    }
}

/// An entry of a list: the file it is about, by its path in the folder, what is to be said, and a button.
fn line(
    (icon, color): (&str, Hsla),
    path: &str,
    said: SharedString,
    more: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let (within, title) = path.rsplit_once(['/', '\\']).unwrap_or(("", path));
    row()
        .relative()
        .gap(px(12.))
        .py(px(8.))
        .child(soft_tile(icon, color, TILE, cx))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(
                    row()
                        .gap(px(8.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(ows_ui::cut::cut(title.to_owned())),
                        )
                        // Where it is gives way before what it is called.
                        .child(
                            quiet(within.to_owned(), cx)
                                .flex_shrink(8.)
                                .min_w_0()
                                .truncate(),
                        ),
                )
                .child(quiet(said, cx)),
        )
        .children(more)
        .named(format!("line {path}"))
        .into_any_element()
}

/// The sign of something that happened to a file.
fn sign(what: What) -> &'static str {
    match what {
        What::Conflict => "call_split",
        What::CopyOfReadOnly => "content_copy",
        What::Replaced => "history",
        What::TrashedHere | What::TrashedThere => "delete",
        What::RemovedProtected => "lock",
        What::Recovered | What::PutBack => "undo",
        What::PlaceGone => "folder",
    }
}

fn name(state: &State) -> &'static str {
    match state {
        State::Looking => "looking",
        State::Working => "working",
        State::Even => "even",
        State::Paused => "paused",
        State::Offline => "offline",
        State::SignedOut => "signed-out",
        State::Asking(_) => "asking",
        State::Stuck(_) => "stuck",
        State::Broken => "broken",
    }
}
