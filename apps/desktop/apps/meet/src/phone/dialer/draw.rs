//! How a number on its way to being called looks: under the field for people, or over the keys.

use super::{Closed, Dialer, Known};
use crate::{
    call::look::{filled, icon_of},
    phone::{
        facts::is_number,
        keypad::{self, LOW, Measure},
    },
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, MouseButton, Role, SharedString, TextAlign, Window,
    deferred, div, prelude::*, px,
};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::Input,
};
use ows_ui::{
    Named, Paints, Words,
    fields::{Offer, problem, select},
    parts::{avatar, button, column, glyph, icon_button, quiet, row, symbol},
    people::person,
};

impl Dialer {
    fn draw_call(&self, size: f32, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let phone = self.phone.read(cx);
        let can = self.ready.is_some() && !phone.busy && phone.status.ready;
        let label = match &self.ready {
            Some(ready) => cx.text_with(
                "meet.phone.dial",
                &[("number", ready.number.clone().into())],
            ),
            None => cx.text("meet.calls.call"),
        };
        let (ground, ink) = if can {
            (paint.success, paint.surface)
        } else {
            (paint.success.opacity(0.24), paint.on_surface_variant)
        };
        div().relative().flex_none().child(
            // As the page has it: 24 beside the field, 32 under the keys.
            filled(button("dial"), ground, ink, cx)
                .with_size(icon_of(if size <= 40. { 24. } else { 32. }))
                .size(px(size))
                .rounded_full()
                .loading(phone.busy)
                .disabled(!can)
                .accessibility_label(label.clone())
                .tooltip(label)
                .icon(glyph("call-fill"))
                .on_click(cx.listener(|this, _, _, cx| this.dial(cx)))
                .named("dial"),
        )
    }

    /// One who fits, to be taken with a click.
    fn draw_known(&self, one: &Known, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let paint = cx.paint();
        let number = one.number.clone();
        let face = match &one.user {
            Some(user) => {
                let picture = self.names.read(cx).member(user);
                let picture = picture.and_then(|member| member.picture.clone());
                person(user, one.name.clone(), picture, 24., cx).into_any_element()
            }
            None => avatar(one.name.clone(), None::<String>, 24.).into_any_element(),
        };
        row()
            .id(SharedString::from(format!("match {number}")))
            .role(Role::Button)
            .relative()
            .justify_center()
            .w_full()
            .min_h(px(36.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(px(12.))
            .cursor_pointer()
            .hover(|row| row.bg(paint.surface_container))
            .child(face)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(one.name.clone()),
            )
            .child(quiet(number.clone(), cx).flex_none())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.change(number.clone(), window, cx);
            }))
            .named(format!("match {}", one.number))
    }

    fn draw_matches(&self, known: &[Known], cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let (first, more) = (&known[0], &known[1..]);
        let toggle = (!more.is_empty()).then(|| {
            let text = if self.all {
                cx.text("meet.phone.lessMatches")
            } else {
                cx.text_with("meet.phone.moreMatches", &[("count", more.len().into())])
            };
            div().relative().child(
                Button::new("more-matches")
                    .link()
                    .label(text)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.all = !this.all;
                        cx.notify();
                    }))
                    .named("more-matches"),
            )
        });
        let list = (self.all && !more.is_empty()).then(|| {
            let rows: Vec<_> = more.iter().map(|one| self.draw_known(one, cx)).collect();
            deferred(
                column()
                    .id("matches")
                    .absolute()
                    .top_full()
                    .left_0()
                    .w_full()
                    .max_h(px(220.))
                    .overflow_y_scroll()
                    .occlude()
                    .p(px(6.))
                    .rounded(px(16.))
                    .bg(paint.surface)
                    .shadow_lg()
                    .border_1()
                    .border_color(paint.outline_variant)
                    .children(rows),
            )
        });
        // As wide as the keys where they are largest.
        column()
            .relative()
            .items_center()
            .w(px(292.))
            .max_w_full()
            .child(self.draw_known(first, cx))
            .children(toggle)
            .children(list)
    }

    /// Whom the number leads to, and how.
    fn draw_way(&self, centered: bool, cx: &mut Context<Self>) -> Div {
        let status = self.phone.read(cx).status.clone();
        let strong = |text: SharedString| {
            let line = div().max_w_full().truncate();
            line.font_weight(FontWeight::MEDIUM).child(text)
        };
        let contact = self.contacts.iter().find(|one| one.number == self.digits);
        let contact = contact.map(|one| SharedString::from(one.name.clone()));
        let member = status.extension(&self.digits).map(|one| one.user.clone());
        let line = self.ready.as_ref().and_then(|ready| ready.line.clone());
        let line = line.and_then(|line| status.line(&line).cloned());
        let known = self.known(cx);
        let way = row().flex_wrap().gap_x(px(9.)).gap_y(px(3.)).min_w_0();
        let way = if centered { way.justify_center() } else { way };
        let quietly = |id: &str, cx: &App| quiet(cx.text(id), cx).text_size(px(13.));
        match (&self.ready, member, line) {
            _ if !status.ready => way.child(quietly("meet.phone.down", cx)),
            _ if self.phone.read(cx).busy => way.child(quietly("meet.phone.calling", cx)),
            (Some(_), Some(user), _) => {
                let names = self.names.read(cx);
                let picture = names.member(&user).and_then(|one| one.picture.clone());
                let name = names.name(&user, cx);
                let number = [("number", self.digits.clone().into())];
                way.child(person(&user, name.clone(), picture, 28., cx))
                    .child(strong(name))
                    .child(quiet(cx.text_with("meet.phone.extension", &number), cx))
            }
            (Some(ready), None, Some(line)) => {
                let from = [
                    ("name", line.name.into()),
                    ("number", ready.from.clone().into()),
                ];
                let written = (ready.number != self.digits).then(|| ready.number.clone());
                way.children(contact.map(strong))
                    .children(written.map(|number| quiet(number, cx).text_size(px(13.))))
                    .child(quiet(cx.text_with("meet.phone.company", &from), cx).text_size(px(13.)))
                    .child(
                        div()
                            .w_full()
                            .when(centered, Styled::text_center)
                            .child(quiet(cx.text("meet.phone.charges"), cx)),
                    )
            }
            _ if self.refused && contact.is_some() => way
                .children(contact.map(strong))
                .child(quietly("meet.phone.denied", cx)),
            _ if !known.is_empty() => way.child(self.draw_matches(&known, cx)),
            _ if self.refused || self.digits.contains(['*', '#']) => {
                way.child(quietly("meet.phone.denied", cx))
            }
            _ if !centered => way.child(quietly("meet.phone.hint", cx)),
            _ => way,
        }
    }

    /// A choice of the line, where the person has more than one and the number is nobody's extension.
    fn draw_lines(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let status = &self.phone.read(cx).status;
        let outside = is_number(&self.digits) && status.extension(&self.digits).is_none();
        if !outside || status.lines.len() < 2 {
            return None;
        }
        let none = Offer::new("", cx.text("meet.phone.from"));
        let lines = status.lines.iter();
        let lines =
            lines.map(|line| Offer::new(&line.id, format!("{} · {}", line.name, line.number)));
        let now = self.way(cx).unwrap_or_default();
        let this = cx.entity().downgrade();
        let set = move |line: String, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                this.line = Some(line).filter(|line| !line.is_empty());
                this.look(cx);
            });
        };
        let offers = std::iter::once(none).chain(lines).collect();
        Some(select("phone-line", &now, offers, false, set).into_any_element())
    }

    /// Why the last call of this number failed, in the words of the network and in ours.
    fn draw_trouble(&self, cx: &App) -> Option<AnyElement> {
        let phone = self.phone.read(cx);
        if let Some(trouble) = phone.problem {
            return Some(problem(cx.text(trouble.text()), cx).into_any_element());
        }
        let (ready, failed) = (self.ready.as_ref()?, self.failed.as_ref()?);
        let same = failed.number == ready.number && failed.line == ready.line;
        if !same || phone.last.as_ref() != Some(&failed.id) {
            return None;
        }
        let said = failed.diagnostic.as_ref()?;
        let text = cx.text(match said.status {
            Some(488) => "meet.phone.codec",
            _ if said.media_error => "meet.phone.codec",
            Some(486) => "meet.phone.busy",
            _ => "meet.phone.refused",
        });
        let code = said.status.map(|status| {
            let detail = said.detail.as_deref().unwrap_or_default();
            format!("SIP {status} {detail}").trim().to_owned() + "\u{2002}"
        });
        let text = format!("{}{text}", code.unwrap_or_default());
        Some(problem(text, cx).into_any_element())
    }

    pub fn my_number(&self, cx: &App) -> Div {
        let number = self.phone.read(cx).status.number.clone();
        let text = cx.text_with("meet.phone.me", &[("number", number.into())]);
        row()
            .gap(px(6.))
            .text_size(px(13.))
            .text_color(cx.paint().on_surface_variant)
            .child(symbol("call").size(px(16.)))
            .child(text)
    }

    /// Under the field for people, which holds the number.
    pub fn draw_line(&self, cx: &mut Context<Self>) -> Div {
        column()
            .gap(px(8.))
            .child(
                row()
                    .gap(px(12.))
                    .min_h(px(44.))
                    .child(div().flex_1().min_w_0().child(self.draw_way(false, cx)))
                    .children(self.draw_lines(cx))
                    .child(self.draw_call(40., cx)),
            )
            .children(self.draw_trouble(cx))
    }

    fn draw_erase(&self, size: f32, cx: &mut Context<Self>) -> Option<Div> {
        (!self.digits.is_empty()).then(|| {
            let button = icon_button("erase", "backspace", cx.text("meet.phone.erase"));
            row().justify_center().size(px(size)).relative().child(
                button
                    .with_size(icon_of(24.))
                    .size(px(44.))
                    .rounded_full()
                    .tooltip(cx.text("meet.phone.clearNumber"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            let clear =
                                |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                                    this.change(String::new(), window, cx);
                                    this.focus(window, cx);
                                };
                            this.hold(clear, window, cx);
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| {
                            this.let_go();
                        }),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.let_go() {
                            this.erase(window, cx);
                        }
                    }))
                    .named("erase"),
            )
        })
    }
}

impl Render for Dialer {
    /// The keys, with the number over them.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let measure = Measure::of(window);
        let low = f32::from(window.viewport_size().height) <= LOW;
        let size = match self.digits.len() {
            0 => 22.,
            1..=9 => 40.,
            10..=14 => 34.,
            _ => 26.,
        };
        let head = match self.draw_lines(cx) {
            Some(lines) => lines,
            None => self.my_number(cx).into_any_element(),
        };
        let this = cx.entity().downgrade();
        let dress = |key: char, button: Button| {
            let button = button.on_click(cx.listener(move |this, _, window, cx| {
                if this.let_go() {
                    this.press(key, window, cx);
                }
            }));
            if key != '0' {
                return button;
            }
            let (down, out) = (this.clone(), this.clone());
            button
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    let _ = down.update(cx, |this, cx| {
                        let plus =
                            |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                                this.change(format!("+{}", this.digits), window, cx);
                            };
                        this.hold(plus, window, cx);
                    });
                })
                .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                    let _ = out.update(cx, |this, _| this.let_go());
                })
        };
        let keys = keypad::keys(measure, &paint, true, dress, cx);
        let foot = match self.draw_trouble(cx) {
            Some(trouble) => trouble,
            None => quiet(cx.text("meet.phone.emergency"), cx).into_any_element(),
        };
        column()
            .id("dialer")
            .on_key_down(cx.listener(Self::on_key))
            .w_full()
            .max_w(px(436.))
            .items_center()
            .px(px(20.))
            .pt(px(if low { 6. } else { 12. }))
            .pb(px(if low { 10. } else { 18. }))
            .rounded(px(28.))
            .border_1()
            .border_color(paint.outline_variant)
            .bg(paint.surface)
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .min_h(px(44.))
                    .child(head)
                    .child(
                        icon_button("close-keypad", "close", cx.text("meet.phone.closeKeypad"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed)))
                            .named("close-keypad"),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .relative()
                    .child(
                        Input::new(&self.input)
                            .aria_label(cx.text("meet.phone.number"))
                            .appearance(false)
                            .text_align(TextAlign::Center)
                            .text_size(px(size))
                            .line_height(px(44.))
                            .h(px(if low { 44. } else { 54. })),
                    )
                    .named("number"),
            )
            .child(
                row()
                    .justify_center()
                    .w_full()
                    .min_h(px(if low { 44. } else { 60. }))
                    .pb(px(6.))
                    .child(self.draw_way(true, cx)),
            )
            .child(keys)
            .child(
                row()
                    .w(px(measure.width()))
                    .mt(px(measure.row + 8.))
                    .gap(px(measure.column))
                    .child(div().size(px(measure.key)))
                    .child(self.draw_call(measure.key, cx))
                    .children(self.draw_erase(measure.key, cx)),
            )
            .child(div().pt(px(if low { 8. } else { 14. })).child(foot))
            .named("dialer")
    }
}
