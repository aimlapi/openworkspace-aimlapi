//! How a presented file stands on the stage: its editor, over it who presents and what can be done about it, and for
//! the presenter of a deck the way through its slides.

use super::{Aside, Presented, Slide, place};
use crate::call::look::{dark, filled};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, div, prelude::*, px,
};
use gpui_component::{Disableable, button::Button, scroll::ScrollableElement};
use ows_ui::{
    Named, Route, Words, kind,
    look::over,
    parts::{button, column, glyph, row, symbol},
    when::length,
    workspace::open_in_browser,
};

/// Under this width what the presenter alone sees stands under the file.
const BESIDE: f32 = 900.;

impl Presented {
    fn pill(icon: &str, text: SharedString, cx: &App) -> Div {
        let paint = dark(cx);
        row()
            .relative()
            .flex_none()
            .h(px(28.))
            .px(px(10.))
            .gap(px(6.))
            .rounded(px(8.))
            .bg(paint.surface_container_high)
            .text_size(px(12.))
            .line_height(px(18.))
            .child(symbol(icon).size(px(16.)))
            .child(text)
    }

    /// A button of the file's own bars. What is on, or the one to press now, has the colour.
    fn button(
        &self,
        id: &'static str,
        icon: &str,
        text: SharedString,
        on: bool,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Button {
        let paint = dark(cx);
        let (ground, ink) = if on {
            (paint.primary_container, paint.on_primary_container)
        } else {
            (paint.surface_container_high, paint.on_surface)
        };
        filled(button(id), ground, ink, cx)
            .h(px(28.))
            .rounded(px(8.))
            .icon(glyph(icon).size(px(16.)))
            .label(text)
            .on_click(cx.listener(move |this, _, window, cx| then(this, window, cx)))
    }

    /// Who presents, and where the person is beside them.
    fn who(&self, cx: &App) -> Option<SharedString> {
        let now = self.now()?;
        let name = &now.presenter.name;
        if self.is_mine(cx) {
            return Some(cx.text("meet.present.youArePresenting"));
        }
        let named = |id: &str| cx.text_with(id, &[("name", name.into())]);
        if self.follows {
            return Some(named("meet.present.following"));
        }
        if let Some(at) = self.at() {
            let given = [("name", name.into()), ("n", (at as i64 + 1).into())];
            return Some(cx.text_with("meet.present.presenterOnSlide", &given));
        }
        let cells = place::cells(self.view()).filter(|_| now.file.kind == "sheet");
        Some(match cells {
            Some(cells) => {
                let given = [("name", name.into()), ("cell", cells.first.into())];
                cx.text_with("meet.present.presenterAtCell", &given)
            }
            None => named("meet.present.browsingOwn"),
        })
    }

    /// What the agent says about the file, and what has it speak and be silent.
    fn speaking(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let narration = self.now().and_then(|it| it.narration.clone());
        let narration = narration.unwrap_or_default();
        let lecture = narration.lecture.as_deref();
        let speaks = narration.active || lecture == Some("playing");
        let mut parts = vec![];
        if speaks {
            let text = match (narration.page_number, narration.total_pages) {
                (Some(at), Some(of)) => {
                    let given = [("current", at.into()), ("total", of.into())];
                    cx.text_with("meet.present.narratingPage", &given)
                }
                _ => cx.text("meet.present.narrating"),
            };
            let pill = Self::pill("volume_up", text, cx).named("narrating");
            parts.push(pill.into_any_element());
        }
        let held = self.hosting.read(cx).is_held();
        if !speaks && lecture == Some("paused") {
            let text = if held {
                "meet.hosting.state.held"
            } else {
                "meet.present.paused"
            };
            let pill = Self::pill("pause", cx.text(text), cx).named("lecture-paused");
            parts.push(pill.into_any_element());
        }
        if !self.has_speaker(cx) {
            return parts;
        }
        let why = match (held, self.narrates) {
            (true, _) => Some("meet.present.narrateHeld"),
            (_, Some(false)) => Some("meet.present.narrateUnavailable"),
            _ => None,
        };
        let why = why.map(|why| cx.text(why));
        let off = self.busy || why.is_some();
        if lecture.is_some() || !speaks {
            let (id, icon, text, action) = match lecture {
                Some("playing") => (
                    "pause-lecture",
                    "pause",
                    "meet.present.pauseLecture",
                    "pause",
                ),
                Some(_) => (
                    "resume-lecture",
                    "play_arrow",
                    "meet.present.resumeLecture",
                    "resume",
                ),
                None => (
                    "start-lecture",
                    "play_arrow",
                    "meet.present.startLecture",
                    "lecture",
                ),
            };
            let button = self.button(id, icon, cx.text(text), true, cx, move |this, _, cx| {
                this.narrate(Some(action), cx);
            });
            let stops = lecture == Some("playing");
            let button = button.disabled(if stops { self.busy } else { off });
            let button = button.when_some(why.clone(), Button::tooltip).named(id);
            parts.push(button.into_any_element());
        }
        let (id, icon, text, action) = if speaks || lecture.is_some() {
            (
                "stop-narration",
                "stop_circle",
                "meet.present.stopNarration",
                Some("stop"),
            )
        } else if self.now().is_some_and(|it| it.file.kind == "slide") {
            ("narrate", "volume_up", "meet.present.narrateSlide", None)
        } else {
            ("narrate", "volume_up", "meet.present.narratePage", None)
        };
        let button = self.button(id, icon, cx.text(text), false, cx, move |this, _, cx| {
            this.narrate(action, cx);
        });
        let off = if action.is_some() { self.busy } else { off };
        let button = button.disabled(off).when_some(why, Button::tooltip);
        parts.push(button.named(id).into_any_element());
        parts
    }

    fn head(&self, cx: &mut Context<Self>) -> Option<Div> {
        let now = self.now()?.clone();
        let (mine, hosts) = (self.is_mine(cx), self.room.read(cx).hosts());
        let opens = self.may_open(cx);
        let paint = dark(cx);
        let (icon, color) = kind::look(kind::of(&now.file.kind, &now.file.name), cx);
        // Where a name would keep no room beside all that can be done, that goes below it.
        let title = row()
            .min_w(px(280.))
            .flex_1()
            .gap(px(8.))
            .child(symbol(icon).size(px(18.)).flex_none().text_color(over(
                gpui::white(),
                0.5,
                color,
            )))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(ows_ui::cut::cut(now.file.name.clone())),
            )
            .children(self.who(cx).map(|who| {
                div()
                    .relative()
                    .flex_none()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(paint.on_surface_variant)
                    .child(who)
                    .named(if self.follows || mine {
                        "presenter"
                    } else {
                        "presenter-elsewhere"
                    })
            }));
        let mut acts = self.speaking(cx);
        if !mine && opens {
            // The client is not told when the person turns a page in the editor themselves, so they say it.
            let button = if self.follows {
                self.button(
                    "look-around",
                    "visibility",
                    cx.text("meet.present.browse"),
                    false,
                    cx,
                    |this, _, cx| this.follow(false, cx),
                )
                .named("look-around")
            } else {
                self.button(
                    "follow-presenter",
                    "visibility",
                    cx.text("meet.present.followPresenter"),
                    true,
                    cx,
                    |this, _, cx| this.follow(true, cx),
                )
                .named("follow-presenter")
            };
            acts.push(button.into_any_element());
        }
        if opens {
            let text = match now.file.kind.as_str() {
                "sheet" => "meet.present.openInSheets",
                "slide" => "meet.present.openInSlides",
                "pdf" => "meet.present.openInPdf",
                _ => "meet.present.openInDocs",
            };
            let to = place::address(&now.file.id, &now.file.kind, now.view.as_ref());
            let button = self.button(
                "open-presented",
                "open_in_new",
                cx.text(text),
                false,
                cx,
                move |_, window, cx| ows_ui::open(to.clone(), window, cx),
            );
            acts.push(button.named("open-presented").into_any_element());
        }
        if !mine && hosts {
            let text = cx.text("meet.present.takeOver");
            let button = self.button("take-over", "present_to_all", text, false, cx, {
                |this, _, cx| this.take_over(cx)
            });
            // It would be theirs to present what they cannot open.
            let button = button.disabled(self.busy || !opens);
            acts.push(button.named("take-over").into_any_element());
        }
        if mine || hosts {
            let text = cx.text("meet.control.stopPresenting");
            let button = self.button(
                "stop-file",
                "stop_circle",
                text,
                false,
                cx,
                |this, _, cx| {
                    this.stop(cx);
                },
            );
            let button = button.disabled(self.busy).named("stop-file");
            acts.push(button.into_any_element());
        }
        Some(
            row()
                .flex_none()
                .flex_wrap()
                .px(px(12.))
                .py(px(8.))
                .gap(px(8.))
                .child(title)
                .child(row().flex_wrap().gap(px(6.)).children(acts)),
        )
    }

    /// What the person may not do with the file, and what the others do not see of theirs.
    fn notes(&self, cx: &App) -> Vec<Div> {
        let paint = dark(cx);
        let line = |icon: &str, text: SharedString| {
            row()
                .relative()
                .flex_none()
                .items_start()
                .px(px(12.))
                .pb(px(8.))
                .gap(px(6.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(paint.on_surface_variant)
                .child(symbol(icon).size(px(16.)).flex_none())
                .child(div().min_w_0().child(text))
        };
        let Some(now) = self.now() else {
            return vec![];
        };
        if self.is_mine(cx) {
            let text = if now.file.kind == "slide" {
                "meet.present.sharedSlide"
            } else {
                "meet.present.sharedFile"
            };
            return vec![line("info", cx.text(text)).named("what-is-shared")];
        }
        let looks = match self.only_looks() {
            Some("organization") => Some(cx.text("meet.present.viewOnlyOrgBanner")),
            Some("presenter") => Some(cx.text_with(
                "meet.present.viewOnlyPresenterBanner",
                &[("name", (&now.presenter.name).into())],
            )),
            _ => None,
        };
        let looks = looks.map(|text| line("lock", text).named("view-only"));
        looks.into_iter().collect()
    }

    /// In place of the editor, for whoever may see the file only here and now.
    fn elsewhere(&self, cx: &mut Context<Self>) -> Div {
        let code = self.room.read(cx).code();
        let paint = dark(cx);
        column()
            .relative()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .p(px(24.))
            .text_center()
            .child(
                symbol("lock")
                    .size(px(32.))
                    .text_color(paint.on_surface_variant),
            )
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(cx.text("meet.present.temporaryAccessOnly")),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_color(paint.on_surface_variant)
                    .child(cx.text("meet.present.temporaryHere")),
            )
            .children(code.map(|code| {
                let text = cx.text("meet.present.inBrowser");
                let button = self.button(
                    "present-in-browser",
                    "open_in_new",
                    text,
                    true,
                    cx,
                    move |_, _, cx| {
                        open_in_browser(&Route::of(["meet", &code]), cx);
                    },
                );
                div().relative().child(button.named("present-in-browser"))
            }))
            .named("only-in-browser")
    }

    fn title_of(&self, at: usize, cx: &App) -> SharedString {
        match self.deck.get(at).and_then(Slide::title) {
            Some(title) => title.to_owned().into(),
            None => {
                let given = [("number", (at as i64 + 1).into())];
                cx.text_with("meet.present.slideNumber", &given)
            }
        }
    }

    fn heading(icon: &str, text: SharedString) -> Div {
        row()
            .gap(px(6.))
            .font_weight(FontWeight::MEDIUM)
            .child(symbol(icon).size(px(16.)))
            .child(text)
    }

    /// The slides to choose from.
    fn slides(&self, cx: &mut Context<Self>) -> Div {
        let paint = dark(cx);
        let now = self.at();
        let lines = (0..self.deck.len()).map(|at| {
            let on = now == Some(at);
            row()
                .id(("slide", at))
                .role(Role::Button)
                .relative()
                .gap(px(8.))
                .px(px(8.))
                .py(px(6.))
                .rounded(px(8.))
                .cursor_pointer()
                .map(|line| {
                    if on {
                        line.bg(paint.primary_container)
                            .text_color(paint.on_primary_container)
                    } else {
                        line.hover(|line| line.bg(paint.surface_hover))
                    }
                })
                .child(
                    div()
                        .flex_none()
                        .w(px(20.))
                        .text_right()
                        .child((at + 1).to_string()),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(ows_ui::cut::cut(self.title_of(at, cx))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(slide) = this.deck.get(at) {
                        this.turn(slide.id.clone(), this.played.is_some(), false, cx);
                    }
                }))
                .named(format!("slide {}", at + 1))
        });
        let lines: Vec<_> = lines.collect();
        column()
            .gap(px(4.))
            .child(Self::heading("slideshow", cx.text("meet.present.slides")))
            .children(lines)
    }

    fn own_notes(&self, cx: &App) -> Div {
        let paint = dark(cx);
        let notes = self.at().and_then(|at| self.deck.get(at));
        let notes = notes.map(|slide| slide.notes.trim());
        let notes = match notes.filter(|notes| !notes.is_empty()) {
            Some(notes) => notes.to_owned().into(),
            None => cx.text("meet.present.noNotes"),
        };
        column()
            .relative()
            .gap(px(8.))
            .child(Self::heading(
                "sticky_note_2",
                cx.text("meet.present.speakerNotes"),
            ))
            .child(
                row()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(paint.on_surface_variant)
                    .child(symbol("lock").size(px(14.)))
                    .child(cx.text("meet.present.speakerNotesPrivate")),
            )
            .child(div().line_height(px(22.)).child(notes))
            .named("speaker-notes")
    }

    /// What comes next in the slideshow, which only the presenter knows.
    fn next(&self, cx: &App) -> Option<Div> {
        let next = self.at()? + 1;
        self.deck.get(next)?;
        let paint = dark(cx);
        Some(
            column()
                .relative()
                .gap(px(4.))
                .child(Self::heading("slideshow", cx.text("meet.present.preview")))
                .child(
                    div()
                        .p(px(10.))
                        .rounded(px(8.))
                        .bg(paint.surface_container_high)
                        .child(self.title_of(next, cx)),
                )
                .named("next-slide-title"),
        )
    }

    /// What the presenter of a deck sees beside it.
    fn side(&self, beside: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let console = self.console && self.played.is_some();
        let body = match self.aside {
            _ if console => column()
                .gap(px(16.))
                .children(self.next(cx))
                .child(self.own_notes(cx)),
            Aside::Slides => self.slides(cx),
            Aside::Notes => self.own_notes(cx),
            Aside::Nothing => return None,
        };
        let frame = div().flex_none().map(|frame| {
            if beside {
                frame.w(px(260.)).h_full()
            } else {
                frame.w_full().h(px(160.))
            }
        });
        let body = column().p(px(12.)).child(body);
        let body = div().size_full().overflow_y_scrollbar().child(body);
        Some(frame.child(body).into_any_element())
    }

    /// The way through the slides.
    fn deck_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.is_mine(cx) || self.deck.is_empty() {
            return None;
        }
        let (at, of) = (self.at().unwrap_or(0), self.deck.len());
        let plays = self.played.is_some();
        let count = [
            ("current", (at as i64 + 1).into()),
            ("total", (of as i64).into()),
        ];
        let count = cx.text_with("meet.present.slideOf", &count);
        let paint = dark(cx);
        let step = |id: &'static str, icon: &str, text: &str, on: bool, cx: &mut Context<Self>| {
            let button = button(id);
            let button = filled(button, paint.surface_container_high, paint.on_surface, cx);
            div().relative().child(
                button
                    .size(px(32.))
                    .rounded_full()
                    .icon(glyph(icon).size(px(20.)))
                    .tooltip(cx.text(text))
                    .disabled(if on { at + 1 >= of } else { at == 0 })
                    .on_click(cx.listener(move |this, _, _, cx| this.step(on, cx)))
                    .named(id),
            )
        };
        let back = step(
            "previous-slide",
            "chevron_left",
            "meet.present.previousSlide",
            false,
            cx,
        );
        let on = step(
            "next-slide",
            "chevron_right",
            "meet.present.nextSlide",
            true,
            cx,
        );
        let (id, icon, text) = if plays {
            ("end-show", "stop_circle", "meet.present.exitPlayback")
        } else {
            ("start-show", "slideshow", "meet.present.play")
        };
        let play = self.button(id, icon, cx.text(text), true, cx, move |this, _, cx| {
            this.play(!plays, cx);
        });
        let mut toggles = vec![];
        if plays {
            let text = cx.text("meet.present.presenterView");
            let button = self.button(
                "presenter-view",
                "sticky_note_2",
                text,
                self.console,
                cx,
                |this, _, cx| {
                    this.console = !this.console;
                    cx.notify();
                },
            );
            toggles.push(button.named("presenter-view"));
        } else {
            let choices = [
                (
                    Aside::Slides,
                    "slide-list",
                    "slideshow",
                    "meet.present.slides",
                ),
                (
                    Aside::Notes,
                    "slide-notes",
                    "sticky_note_2",
                    "meet.present.speakerNotes",
                ),
            ];
            for (aside, id, icon, text) in choices {
                let on = self.aside == aside;
                let button = self.button(id, icon, cx.text(text), on, cx, move |this, _, cx| {
                    this.aside = if on { Aside::Nothing } else { aside };
                    cx.notify();
                });
                toggles.push(button.named(id));
            }
        }
        let since = self.played.filter(|_| self.console);
        let since = since.map(|since| {
            let text = length(since.elapsed().as_secs() as i64);
            Self::pill("schedule", text.into(), cx).named("show-time")
        });
        Some(
            row()
                .flex_none()
                .flex_wrap()
                .justify_center()
                .gap(px(8.))
                .p(px(8.))
                .child(back)
                .child(
                    div()
                        .relative()
                        .min_w(px(48.))
                        .text_center()
                        .child(count)
                        .named(format!("at-slide {}", at + 1)),
                )
                .child(on)
                .child(div().relative().child(play.named(id)))
                .children(toggles.into_iter().map(|it| div().relative().child(it)))
                .children(since),
        )
    }
}

impl Render for Presented {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = dark(cx);
        let beside = f32::from(window.viewport_size().width) >= BESIDE;
        let page = match &self.page {
            Some((_, page)) => div().size_full().child(page.clone()).into_any_element(),
            None if self.now().is_some() && !self.may_open(cx) => {
                self.elsewhere(cx).into_any_element()
            }
            None => div().into_any_element(),
        };
        let page = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(page);
        let side = self.side(beside, cx);
        let middle = if beside {
            row().items_start().child(page.h_full()).children(side)
        } else {
            column().child(page).children(side)
        };
        column()
            .size_full()
            .rounded(px(8.))
            .overflow_hidden()
            .bg(paint.surface_container)
            .text_color(paint.on_surface)
            .children(self.head(cx))
            .children(self.notes(cx))
            .child(middle.flex_1().min_h_0().w_full())
            .children(self.deck_bar(cx))
            .named("presented")
    }
}
