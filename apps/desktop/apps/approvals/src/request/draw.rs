//! How one request is drawn: its head, what it asks for, its summary, and the bar with what may be done.

use super::{RequestView, Said, sum_of};
use crate::{
    answers, chain,
    inbox::state_chip,
    model::{Request, Summary},
    tone::group_title,
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, Render, SharedString, Window, div,
    prelude::*, px,
};
use gpui_component::{Disableable, button::ButtonVariants, menu::DropdownMenu};
use ows_ui::{
    CallError, Loaded, Named, Paints, When, Words,
    parts::{
        banner, button, card, chip, column, empty, failed, field, glyph, heading, icon_button,
        input, main_head, menu_item, quiet, row, small_button, symbol, tiny_icon_button, waiting,
    },
    people::person,
};

/// How wide the two halves of a request want to be before they stand one under the other.
const FORM: f32 = 400.;
const WAY: f32 = 260.;

impl RequestView {
    fn draw_head(&self, cx: &mut Context<Self>) -> Div {
        let request = self.request.ready();
        let title = request
            .map(|request| request.title.clone())
            .unwrap_or_default();
        let menu = request.map(|request| {
            let (view, request) = (cx.entity(), request.clone());
            div().relative().named("request-menu").child(
                icon_button(
                    "request-menu",
                    "more_vert",
                    cx.text("approvals.action.more"),
                )
                .dropdown_menu(move |menu, _, cx| {
                    let act = |act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                        let view = view.clone();
                        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                            view.update(cx, |this, cx| act(this, window, cx))
                        }
                    };
                    let mut menu = menu.item(
                        menu_item(
                            "summarize",
                            "wand_stars",
                            cx.text("approvals.action.summarize"),
                        )
                        .on_click(act(Self::summarize)),
                    );
                    if request.can_add_approver {
                        menu = menu.item(
                            menu_item(
                                "add-approver",
                                "person_add",
                                cx.text("approvals.action.addApprover"),
                            )
                            .on_click(act(Self::ask_approver)),
                        );
                    }
                    if request.status == "pending" {
                        menu = menu.item(
                            menu_item(
                                "remind",
                                "notifications",
                                cx.text("approvals.action.remind"),
                            )
                            .on_click(act(Self::ask_remind)),
                        );
                    }
                    if request.can_withdraw {
                        menu = menu.item(
                            menu_item("withdraw", "undo", cx.text("approvals.action.withdraw"))
                                .on_click(act(Self::ask_withdraw)),
                        );
                    }
                    menu
                }),
            )
        });
        let state = request.map(|request| state_chip(&request.status, cx));
        main_head(cx)
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.))
                    .child(heading(title))
                    .children(state),
            )
            .children(menu)
            .child(
                icon_button("close-request", "close", cx.text("approvals.action.close"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Said::Close)))
                    .named("close-request"),
            )
    }

    fn draw_facts(&self, request: &Request, cx: &App) -> Div {
        let paint = cx.paint();
        let plain = |words: SharedString| {
            chip(
                words,
                paint.surface_container_high,
                paint.on_surface_variant,
            )
        };
        let category = request
            .classification
            .as_ref()
            .map(|one| SharedString::from(&one.name));
        let category = category.unwrap_or_else(|| cx.text("approvals.unclassified"));
        let sum = sum_of(request, cx);
        let version = request.template_version.map(|version| {
            plain(cx.text_with("approvals.versionBadge", &[("version", version.into())]))
        });
        let again = (request.resubmission_count > 0).then(|| {
            plain(cx.text_with(
                "approvals.detail.resubmittedCount",
                &[("count", request.resubmission_count.into())],
            ))
        });
        let words = [
            request.template_name.clone().unwrap_or_default(),
            cx.clock().long(request.created_at),
        ];
        row()
            .flex_wrap()
            .gap(px(12.))
            .child(person(
                &request.requester_id,
                request.requester_name.clone(),
                None,
                40.,
                cx,
            ))
            .child(
                column()
                    .flex_1()
                    .min_w(px(200.))
                    .gap(px(2.))
                    .child(
                        row()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .child(request.requester_name.clone()),
                            )
                            .child(plain(category))
                            .children(version)
                            .children(again),
                    )
                    .child(quiet(words.join(" \u{b7} "), cx)),
            )
            .children(sum.map(|sum| {
                div()
                    .text_size(px(24.))
                    .line_height(px(32.))
                    .font_weight(FontWeight::BOLD)
                    .child(sum)
            }))
    }

    fn draw_summary(&self, summary: &Summary, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let points = |label: &str, points: &[String], cx: &App| {
            (!points.is_empty()).then(|| {
                let lines = points.iter().map(|point| {
                    row()
                        .items_start()
                        .gap(px(6.))
                        .child("\u{2022}")
                        .child(div().min_w_0().flex_1().child(point.clone()))
                });
                column()
                    .gap(px(2.))
                    .child(div().font_weight(FontWeight::MEDIUM).child(cx.text(label)))
                    .children(lines)
            })
        };
        let decides = self
            .request
            .ready()
            .is_some_and(|request| request.can_decide);
        let suggested = summary.suggested_comment.clone().map(|words| {
            let taken = self.note == words;
            let button = decides.then(|| {
                let words = words.clone();
                small_button("use-comment")
                    .disabled(taken)
                    .label(cx.text(if taken {
                        "approvals.secretary.used"
                    } else {
                        "approvals.secretary.useComment"
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.note = words.clone();
                        cx.notify();
                    }))
                    .named("use-comment")
            });
            row()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(quiet(words, cx)))
                .children(button)
        });
        card(cx)
            .p(px(16.))
            .gap(px(12.))
            .child(
                row()
                    .gap(px(8.))
                    .child(symbol("wand_stars").size(px(18.)))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(cx.text("approvals.secretary.title")),
                    )
                    .child(chip(
                        cx.text("approvals.aiDisclosure.badge"),
                        paint.surface_container_high,
                        paint.on_surface_variant,
                    ))
                    .child(div().flex_1())
                    .child(
                        tiny_icon_button(
                            "close-summary",
                            "close",
                            cx.text("approvals.action.close"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.summary = None;
                            cx.notify();
                        }))
                        .named("close-summary"),
                    ),
            )
            .child(div().child(summary.summary.clone()))
            .children(points("approvals.secretary.risks", &summary.risks, cx))
            .children(points(
                "approvals.secretary.checks",
                &summary.policy_checks,
                cx,
            ))
            .children(suggested)
            .child(quiet(summary.decision_notice.clone(), cx))
            .relative()
            .named("summary")
    }

    fn draw_request(&self, request: &Request, cx: &mut Context<Self>) -> AnyElement {
        let section = |label: &str, body: AnyElement, cx: &App| {
            column()
                .gap(px(12.))
                .child(group_title(cx.text(label)))
                .child(body)
        };
        let about = self.about.read(cx);
        let cover = request.leave_cover.as_ref().map(|cover| {
            let name = about
                .person(&cover.delegate_user_id)
                .cloned()
                .unwrap_or_default();
            field(
                cx.text("approvals.cover.title"),
                row().child(chain::someone(&cover.delegate_user_id, &name, None, cx)),
                cx,
            )
        });
        let copied = (!request.copy_to.is_empty()).then(|| {
            let people = request
                .copy_to
                .iter()
                .map(|one| chain::someone(&one.user_id, &one.name, None, cx));
            field(
                cx.text("approvals.preview.copyToList"),
                row().flex_wrap().gap(px(6.)).children(people),
                cx,
            )
        });
        let form = column()
            .gap(px(16.))
            .children(cover)
            .child(answers::draw(request, Some(about), cx))
            .children(self.materials.clone())
            .children(copied)
            .into_any_element();
        let route = chain::draw(request, cx).into_any_element();
        let talk = if request.comments.is_empty() {
            quiet(cx.text("approvals.detail.noComments"), cx)
        } else {
            column().gap(px(16.)).children(
                request
                    .comments
                    .iter()
                    .map(|comment| chain::draw_comment(comment, cx)),
            )
        };
        let write = request.can_comment.then(|| {
            row()
                .gap(px(8.))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .child(input(&self.comment, cx))
                        .named("comment"),
                )
                .child(
                    icon_button("post", "send", cx.text("approvals.action.postComment"))
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.post(window, cx)))
                        .named("post"),
                )
        });
        let summary = self
            .summary
            .as_ref()
            .map(|summary| self.draw_summary(summary, cx));
        let discussion = column()
            .gap(px(16.))
            .child(talk)
            .children(write)
            .into_any_element();
        // What is asked for and who decides are seen together where there is room, and one after the other where not.
        let both = row()
            .flex_wrap()
            .items_start()
            .gap(px(24.))
            .child(
                column()
                    .flex_grow(3.)
                    .flex_basis(px(FORM))
                    .min_w_0()
                    .gap(px(24.))
                    .child(section("approvals.detail.formHeading", form, cx))
                    .child(section("approvals.detail.discussion", discussion, cx)),
            )
            .child(
                section("approvals.detail.chainHeading", route, cx)
                    .flex_grow(1.)
                    .flex_basis(px(WAY))
                    .min_w_0()
                    .p(px(16.))
                    .rounded(px(8.))
                    .bg(cx.paint().surface_container_low),
            );
        div()
            .id("request")
            .size_full()
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .child(
                column()
                    .max_w(px(960.))
                    .mx_auto()
                    .gap(px(20.))
                    .px(px(16.))
                    .pt(px(20.))
                    .pb(px(32.))
                    .child(self.draw_facts(request, cx))
                    .children(self.thinking.then(|| waiting(cx).h(px(60.))))
                    .children(summary)
                    .child(both),
            )
            .into_any_element()
    }

    /// The bar with what this person may do. None of it is the first thing Enter does.
    fn draw_acts(&self, request: &Request, cx: &mut Context<Self>) -> Option<Div> {
        let act = |id: &'static str,
                   icon: &str,
                   label: &str,
                   act: fn(&mut Self, &mut Window, &mut Context<Self>),
                   cx: &mut Context<Self>| {
            button(id)
                .icon(glyph(icon))
                .label(cx.text(label))
                .disabled(self.busy)
                .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
        };
        let mut acts: Vec<AnyElement> = vec![];
        if request.can_decide {
            let approve = act(
                "approve",
                "check",
                "approvals.action.approve",
                |this, window, cx| this.ask_decision(true, window, cx),
                cx,
            );
            acts.push(
                approve
                    .primary()
                    .loading(self.busy)
                    .named("approve")
                    .into_any_element(),
            );
            let decline = act(
                "decline",
                "close",
                "approvals.action.decline",
                |this, window, cx| this.ask_decision(false, window, cx),
                cx,
            );
            let decline = decline.text_color(cx.paint().error);
            acts.push(decline.named("decline").into_any_element());
        }
        if request.can_return {
            let back = act(
                "return",
                "undo",
                "approvals.action.return",
                Self::ask_return,
                cx,
            );
            acts.push(back.named("return").into_any_element());
        }
        if request.can_resubmit {
            acts.push(
                act(
                    "write-again",
                    "edit",
                    "approvals.action.editResubmit",
                    Self::write_again,
                    cx,
                )
                .primary()
                .named("write-again")
                .into_any_element(),
            );
        }
        (!acts.is_empty()).then(|| {
            // The one that agrees is the last, at the right, as in a dialog.
            row()
                .flex_none()
                .flex_row_reverse()
                .gap(px(8.))
                .px(px(16.))
                .py(px(10.))
                .border_t_1()
                .border_color(cx.paint().outline_variant)
                .children(acts)
        })
    }
}

impl Render for RequestView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = column().size_full();
        if let Some((paper, _)) = &self.paper {
            return page.child(paper.clone());
        }
        let page = page.child(self.draw_head(cx));
        match &self.request {
            Loaded::Waiting => page.child(waiting(cx)),
            Loaded::Failed(CallError::Refused(refused))
                if matches!(refused.code.as_str(), "not_found" | "forbidden") =>
            {
                page.child(empty(
                    "lock",
                    cx.text("approvals.gone.title"),
                    Some(refused.message.clone().into()),
                    cx,
                ))
            }
            Loaded::Failed(error) => {
                let again = cx.listener(|this, _, _, cx| {
                    this.request = Loaded::Waiting;
                    this.read(cx);
                    cx.notify();
                });
                page.child(failed(error, again, cx))
            }
            Loaded::Ready(request) => page
                .children(
                    (request.status == "returned" && request.can_resubmit)
                        .then(|| banner("undo", cx.text("approvals.returned.lead"), cx)),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(self.draw_request(request, cx))
                        .named(format!("open {}", request.title)),
                )
                .children(self.draw_acts(request, cx)),
        }
    }
}
