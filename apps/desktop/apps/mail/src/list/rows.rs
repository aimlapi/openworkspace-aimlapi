//! The rows of the list: one line each where the list is wide, three where it is narrow.

use super::{star, subject};

use crate::known::Listed;
use crate::{
    Mail, View,
    act::{Act, acts},
    pages::Key,
    reading,
    side::able,
    told,
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, Hsla, IntoElement, Role, SharedString,
    div, linear_color_stop, linear_gradient, prelude::*, px, relative, uniform_list,
};
use gpui_component::{checkbox::Checkbox, scroll::ScrollableElement, skeleton::Skeleton};
use ows_ui::{
    Named, Paints, When, Words,
    cut::{self, Said},
    look::over,
    parts::{
        avatar, chip, column, empty, failed, icon_button, row, small_button, symbol, waiting_rows,
    },
};
use std::ops::Range;

impl Mail {
    pub(super) fn draw_rows(&mut self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        if self.pages.len() == 0 {
            if let Some(error) = &self.problem {
                let again = cx.listener(|this, _, _, cx| {
                    this.problem = None;
                    this.refresh(cx);
                });
                return failed(error, again, cx).into_any_element();
            }
            if !self.pages.is_known() {
                return waiting_rows(8).into_any_element();
            }
            // Out of a search or a label the way back is the inbox.
            let elsewhere = matches!(self.view, View::Search(_) | View::Label(_));
            let (icon, text) = match &self.view {
                View::Search(_) => ("search", "mail.web.nothingFound".to_owned()),
                View::Label(_) => ("label", "mail.web.empty.label".to_owned()),
                view => {
                    let known = View::FOLDERS.iter().find(|(one, ..)| one == view);
                    let (folder, icon) =
                        known.map_or(("inbox", "inbox"), |(_, folder, icon)| (*folder, *icon));
                    (icon, format!("mail.web.empty.{folder}"))
                }
            };
            let back = elsewhere.then(|| {
                small_button("empty-inbox")
                    .label(cx.text("mail.folder.inbox"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show(this.mailbox.clone(), View::Inbox, window, cx);
                    }))
                    .named("empty-inbox")
            });
            return empty(icon, cx.text(&text), None, cx)
                .children(back)
                .named("nothing")
                .into_any_element();
        }
        let rows = uniform_list(
            "messages",
            self.pages.len(),
            cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
                this.read_rows(range.clone(), cx);
                range
                    .map(|at| this.draw_row(at, narrow, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        div()
            .id("rows")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if this.key(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(rows)
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }

    fn draw_row(&self, at: usize, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let height = if narrow { 82. } else { 44. };
        let line = div().id(at).relative().w_full().h(px(height)).child(
            // Between two rows is a hairline, which begins where their words do.
            div()
                .absolute()
                .bottom_0()
                .left(px(16.))
                .right(px(16.))
                .h(px(1.))
                .bg(paint.divider_soft),
        );
        let Some((mailbox, message)) = self.pages.get(at) else {
            let bar = |width: f32| Skeleton::new().w(px(width)).h(px(12.)).rounded(px(4.));
            return line
                .flex()
                .items_center()
                .gap(px(24.))
                .px(px(16.))
                .child(bar(120.))
                .child(bar(if narrow { 160. } else { 420. }))
                .into_any_element();
        };
        let key: Key = (mailbox.to_owned(), message.id.clone());
        let chosen = self.chosen.contains(&key);
        let open = self
            .reading
            .as_ref()
            .is_some_and(|reading| reading.read(cx).is_of(&key));
        let under = self.cursor == Some(at) && self.reading.is_none();
        let held = self.view == View::Drafts && self.held.contains(&message.id);
        let subject = subject(&message.subject, cx);
        let label = format!("{} {subject}", self.who(message, cx));
        // What is read stands back a little behind what is not.
        let read = if message.unread {
            paint.surface
        } else {
            over(paint.surface_container, 0.6, paint.surface)
        };
        let under_mouse = if chosen || open {
            over(paint.primary_container, 0.7, read)
        } else {
            over(paint.state_hover, 1., read)
        };
        let line = line
            .group("message")
            .role(Role::Button)
            .aria_label(SharedString::from(label))
            .cursor_pointer()
            .bg(read)
            .when(held, |line| line.opacity(0.5))
            .on_click(cx.listener({
                let key = key.clone();
                move |this, event: &ClickEvent, window, cx| {
                    let keys = event.modifiers();
                    if keys.shift {
                        this.choose_to(at, cx);
                    } else if keys.platform || keys.control {
                        this.turn_chosen(key.clone(), cx);
                        this.cursor = Some(at);
                    } else {
                        this.open_message(key.clone(), window, cx);
                    }
                }
            }));
        let inner = if narrow {
            self.draw_narrow(&key, message, chosen, cx)
        } else {
            self.draw_wide(&key, message, chosen, under_mouse, cx)
        };
        let ground = div()
            .size_full()
            .rounded(px(6.))
            .border_1()
            .border_color(if under {
                paint.focus_ring
            } else {
                gpui::transparent_black()
            })
            .map(|ground| {
                if chosen || open {
                    ground.bg(under_mouse)
                } else {
                    ground.group_hover("message", |ground| ground.bg(under_mouse))
                }
            });
        line.child(
            div()
                .size_full()
                .px(px(8.))
                .pb(px(1.))
                .child(ground.child(inner)),
        )
        .named(format!("message {}", message.subject))
        .into_any_element()
    }

    /// Who a line is about: who wrote it, or whom it was written to.
    fn who(&self, message: &Listed, cx: &App) -> String {
        if !matches!(self.view, View::Sent | View::Drafts) {
            return told::who(&message.from).0;
        }
        let to = if message.to.is_empty() {
            cx.text("mail.web.noRecipients").to_string()
        } else {
            told::names(&message.to)
        };
        cx.text_with("mail.web.toWhom", &[("to", to.into())])
            .to_string()
    }

    fn draw_tick(&self, key: &Key, message: &Listed, chosen: bool, cx: &mut Context<Self>) -> Div {
        let given = [("subject", (&message.subject).into())];
        let own = key.clone();
        div()
            .relative()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Checkbox::new("choose")
                    .accessibility_label(cx.text_with("mail.files.select", &given))
                    .checked(chosen)
                    .on_change(cx.listener(move |this, _: &bool, _, cx| {
                        cx.stop_propagation();
                        this.turn_chosen(own.clone(), cx);
                    })),
            )
            .named(format!("tick {}", message.subject))
    }

    fn draw_star(&self, key: &Key, message: &Listed, cx: &mut Context<Self>) -> Option<Div> {
        let mailbox = self.mailbox_of(&key.0)?;
        let reason = able(mailbox, "stars").err();
        let on = message.starred == Some(true);
        let text = if on {
            "mail.web.unstar"
        } else {
            "mail.web.star"
        };
        let title = reason
            .clone()
            .flatten()
            .map_or(cx.text(text), SharedString::from);
        Some(
            star(on, title, reason.is_some(), cx, {
                let key = key.clone();
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.star(key.clone(), !on, window, cx);
                })
            })
            .named(format!("star {}", message.subject)),
        )
    }

    fn draw_wide(
        &self,
        key: &Key,
        message: &Listed,
        chosen: bool,
        ground: Hsla,
        cx: &mut Context<Self>,
    ) -> Div {
        let paint = cx.paint();
        let weight = if message.unread {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        };
        let draft = self.view == View::Drafts;
        let files = reading::files::pills(message, key, cx);
        let unread = message.unread;
        let quick = acts(self.mailbox_of(&key.0), &self.view, unread);
        let quick: Vec<_> = quick
            .into_iter()
            .filter(|act| *act != Act::Spam)
            .map(|act| {
                let (name, icon, text) = act.looks();
                let key = key.clone();
                icon_button(name, icon, cx.text(text))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.act(vec![key.clone()], act, window, cx);
                    }))
                    .named(format!("quick {name}"))
            })
            .collect();
        let who = self.who(message, cx);
        // What was written here shows whom it went to.
        let shown = match self.view {
            View::Sent | View::Drafts => message.to.first().unwrap_or(&message.from),
            _ => &message.from,
        };
        // The words run up to the time. What can be done with the message lies over both while the mouse is on it.
        let clear = linear_color_stop(ground.opacity(0.), 0.);
        let quick = row()
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(2.))
            .opacity(0.)
            .group_hover("message", |quick| quick.opacity(1.))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().h_full().w(px(32.)).bg(linear_gradient(
                90.,
                clear,
                linear_color_stop(ground, 1.),
            )))
            .child(row().h_full().bg(ground).children(quick));
        row()
            .relative()
            .size_full()
            .px(px(7.))
            .gap(px(8.))
            .child(self.draw_tick(key, message, chosen, cx))
            .children(self.draw_star(key, message, cx))
            .child(avatar(told::who(shown).0, None::<String>, 24.))
            .child(
                div()
                    // Room for an address, where there is some.
                    .w(relative(0.21))
                    .min_w(px(160.))
                    .max_w(px(232.))
                    .mr(px(8.))
                    .flex_none()
                    .truncate()
                    .font_weight(weight)
                    .when(draft, |who| who.text_color(paint.error))
                    .child(ows_ui::cut::cut(if draft {
                        cx.text("mail.web.draftMark").to_string()
                    } else {
                        who
                    })),
            )
            .children(self.draw_label_chips(message, cx))
            .child(cut::line([
                Said::new(&subject(&message.subject, cx)).weight(weight),
                Said::new(&format!("  {}", preview(message))).ink(paint.on_surface_variant),
            ]))
            .children(files)
            .child(
                row()
                    .flex_none()
                    .min_w(px(64.))
                    .justify_end()
                    .text_size(px(12.))
                    .font_weight(weight)
                    .when(!message.unread, |time| {
                        time.text_color(paint.on_surface_variant)
                    })
                    .child(cx.short(message.received_at)),
            )
            .child(quick)
    }

    fn draw_narrow(
        &self,
        key: &Key,
        message: &Listed,
        chosen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let weight = if message.unread {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        };
        let paint = cx.paint();
        let holds = message.has_attachment == Some(true);
        row()
            .relative()
            .size_full()
            .items_start()
            .px(px(7.))
            .pt(px(8.))
            .gap(px(10.))
            .child(
                div()
                    .pt(px(2.))
                    .child(self.draw_tick(key, message, chosen, cx)),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        row()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(weight)
                                    .child(ows_ui::cut::cut(self.who(message, cx))),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(12.))
                                    .when(!message.unread, |time| {
                                        time.text_color(paint.on_surface_variant)
                                    })
                                    .child(cx.short(message.received_at)),
                            ),
                    )
                    .child(
                        row()
                            .gap(px(6.))
                            .children(self.draw_label_chips(message, cx))
                            .child(cut::line([
                                Said::new(&subject(&message.subject, cx)).weight(weight)
                            ]))
                            .children(holds.then(|| {
                                symbol("attach_file")
                                    .size(px(16.))
                                    .text_color(paint.on_surface_variant)
                            })),
                    )
                    .child(
                        row()
                            .w_full()
                            // Room for the star.
                            .pr(px(24.))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(paint.on_surface_variant)
                            .child(cut::line([Said::new(&preview(message))])),
                    ),
            )
            .children(
                self.draw_star(key, message, cx)
                    .map(|star| div().absolute().right(px(2.)).bottom(px(3.)).child(star)),
            )
    }

    fn draw_label_chips(&self, message: &Listed, cx: &App) -> Vec<Div> {
        let paint = cx.paint();
        let carried = message.labels.as_deref().unwrap_or_default();
        let shown = self.labels.iter().filter(|label| {
            carried.contains(&label.id) && self.view != View::Label(label.id.clone())
        });
        shown
            .take(2)
            .map(|label| {
                chip(
                    label.name.clone(),
                    paint.secondary_container,
                    paint.on_secondary_container,
                )
                .max_w(px(110.))
                .truncate()
            })
            .collect()
    }
}

/// The first words of a message, on one line.
fn preview(message: &Listed) -> String {
    message
        .preview
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
