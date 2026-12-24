//! A record in another system that something of the workspace refers to: which one, how it stood when it was last
//! seen, and the way to it. The workspace keeps no copy of the record itself. The page's view is
//! `modules/automation/client/ExternalReferenceView.tsx`.

use crate::{
    draw::{page, typed},
    flow::Plain,
};
use gpui::{
    AppContext, Context, Div, Entity, FontWeight, IntoElement, Render, SharedString, Subscription,
    Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::ButtonVariants,
    input::{InputEvent, InputState},
};
use ows_api::{
    automation::{
        ExternalRefRefreshStatus, ExternalRefRefreshStatusInput, ExternalRefResolveAnchor,
        ExternalRefResolveAnchorInput, ExternalRefResolveAnchorOutput,
        external_ref_resolve_anchor::Reference as Record,
    },
    knowledge::PassageGet,
};
use ows_ui::{
    Calls, Loaded, Named, Paints, Route, Words, open, open_link,
    parts::{
        button, card, chip, column, failed, glyph, icon_button, quiet, row, symbol, toast_problem,
        waiting_rows,
    },
};
use serde_json::json;

/// Which record is meant, and what of it was cited.
#[derive(Clone)]
struct Target {
    connection: String,
    record: String,
    field: Option<String>,
    revision: Option<String>,
    /// The passage of the search that cites it, which may know the field.
    passage: Option<String>,
    is_cited: bool,
}
impl Target {
    fn of(route: &Route) -> Option<Self> {
        let get = |name: &str| {
            let value = route.get(name)?.trim();
            (!value.is_empty()).then(|| value.to_owned())
        };
        let (field, passage) = (get("field"), get("passage"));
        Some(Self {
            connection: get("connection")?,
            record: get("record")?,
            is_cited: route.get("anchor") == Some("1") || field.is_some() || passage.is_some(),
            revision: get("revision"),
            field,
            passage,
        })
    }
}

/// The place of a record that something refers to.
pub fn place(connection: &str, record: &str, field: Option<&str>) -> Route {
    let route = Route::of(["flows", "external-ref"])
        .with("connection", connection)
        .with("record", record);
    let route = match field {
        Some(field) => route.with("field", field),
        None => route,
    };
    route.with("anchor", "1")
}

/// One record needs no more width than is read well.
fn narrow() -> Div {
    column().w_full().max_w(px(820.)).mx_auto().gap(px(16.))
}

pub struct RecordPage {
    /// Nothing where the link says too little.
    target: Option<Target>,
    answer: Loaded<ExternalRefResolveAnchorOutput>,
    status: Entity<InputState>,
    /// Whether the status was put into the field, which then belongs to the person.
    is_filled: bool,
    saving: bool,
    is_saved: bool,
    _subscriptions: Vec<Subscription>,
}
impl RecordPage {
    pub fn new(route: &Route, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("flows.extref.refreshPlaceholder");
        let status = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let subscriptions = vec![
            cx.subscribe_in(&status, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.is_saved = false;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.save(window, cx),
                _ => {}
            }),
            cx.follow(&["automation.externalRef."], |this, cx| this.resolve(cx)),
        ];
        let mut this = Self {
            target: Target::of(route),
            answer: Loaded::Waiting,
            status,
            is_filled: false,
            saving: false,
            is_saved: false,
            _subscriptions: subscriptions,
        };
        this.read(cx);
        this
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let passage = self.target.as_ref().and_then(|target| {
            let passage = target.passage.clone();
            passage.filter(|_| target.field.is_none())
        });
        let Some(passage) = passage else {
            return self.resolve(cx);
        };
        cx.call::<Plain<PassageGet>>(json!({ "id": passage }), |this, answer, cx| {
            // A passage that cannot be read leaves the record as the link names it, and the server says whether that
            // one may be seen.
            if let (Some(target), Ok(passage)) = (&mut this.target, answer)
                && passage["anchor"]["kind"] == "outsideRecord"
            {
                let get = |name: &str| passage["anchor"][name].as_str().map(str::to_owned);
                target.connection = get("connectionId").unwrap_or_default();
                target.record = get("recordId").unwrap_or_default();
                target.field = get("field");
                let revision = passage["revision"].as_str().map(str::to_owned);
                target.revision = target.revision.take().or(revision);
            }
            this.resolve(cx);
        });
    }
    fn resolve(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let input = ExternalRefResolveAnchorInput {
            connection_id: target.connection,
            record_id: target.record,
            field: target.field,
            revision: target.revision,
        };
        cx.call::<ExternalRefResolveAnchor>(input, |this, answer, cx| {
            this.answer.take(answer);
            cx.notify();
        });
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let record = self.answer.ready().and_then(|it| it.reference.as_ref());
        let status = self.status.read(cx).value().trim().to_owned();
        let Some(record) = record.filter(|_| !status.is_empty() && !self.saving) else {
            return;
        };
        let input = ExternalRefRefreshStatusInput {
            id: Some(record.id.clone()),
            last_seen_status: status,
            ..Default::default()
        };
        self.saving = true;
        cx.notify();
        cx.call_in::<ExternalRefRefreshStatus>(window, input, |this, answer, window, cx| {
            this.saving = false;
            match answer {
                Ok(_) => {
                    this.is_saved = true;
                    this.resolve(cx);
                }
                Err(error) => toast_problem(&error, window, cx),
            }
            cx.notify();
        });
    }

    fn head(&self, name: SharedString, cx: &Context<Self>) -> Div {
        let paint = cx.paint();
        let label = cx.text("flows.extref.liveReferenceBadge");
        row()
            .gap(px(10.))
            .child(
                icon_button("back", "arrow_back", cx.text("flows.trace.backToTraces"))
                    .on_click(|_, window, cx| open(Route::of(["flows", "traces"]), window, cx))
                    .named("back"),
            )
            .child(
                div()
                    .min_w_0()
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .child(name),
            )
            .child(
                row()
                    .flex_none()
                    .gap(px(4.))
                    .text_color(paint.on_surface_variant)
                    .child(symbol("language").size(px(16.)))
                    .child(chip(
                        label,
                        paint.surface_container_high,
                        paint.on_surface_variant,
                    )),
            )
    }

    fn cited(&self, record: &Record, field: Option<&str>, cx: &Context<Self>) -> Div {
        let paint = cx.paint();
        let mut given = vec![
            ("record", (&record.record_id).into()),
            ("system", (&record.system_name).into()),
        ];
        given.extend(field.map(|field| ("field", field.into())));
        let words = if field.is_some() {
            "flows.extref.anchorBannerField"
        } else {
            "flows.extref.anchorBannerRecord"
        };
        row()
            .items_start()
            .gap(px(10.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(paint.primary)
            .bg(paint.secondary_container)
            .text_color(paint.on_secondary_container)
            .child(symbol("check_circle").size(px(18.)))
            .child(
                column()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(cx.text("flows.extref.anchorBannerTitle")),
                    )
                    .child(cx.text_with(words, &given)),
            )
    }

    fn facts(&self, record: &Record, field: Option<&str>, cx: &Context<Self>) -> Div {
        let paint = cx.paint();
        let fact = |label: &str, value: &str, is_code: bool, is_cited: bool| {
            column()
                .flex_1()
                .min_w(px(220.))
                .gap(px(4.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .border_1()
                .map(|fact| {
                    if is_cited {
                        fact.border_color(paint.primary)
                            .bg(paint.secondary_container)
                            .text_color(paint.on_secondary_container)
                    } else {
                        fact.border_color(paint.surface_container)
                            .bg(paint.surface_container)
                    }
                })
                .child(
                    div()
                        .text_size(px(12.))
                        .when(!is_cited, |label| {
                            label.text_color(paint.on_surface_variant)
                        })
                        .child(cx.text(label)),
                )
                .child(
                    div()
                        .min_w_0()
                        .font_weight(FontWeight::MEDIUM)
                        .when(is_code, |value| {
                            value.font_family("Menlo").text_size(px(12.))
                        })
                        .child(value.to_owned()),
                )
        };
        row()
            .items_stretch()
            .flex_wrap()
            .gap(px(12.))
            .child(fact(
                "flows.extref.system",
                &record.system_name,
                false,
                false,
            ))
            .child(fact(
                "flows.extref.connection",
                &record.connection_id,
                true,
                false,
            ))
            .child(fact(
                "flows.extref.recordType",
                &record.record_type,
                false,
                false,
            ))
            .child(fact(
                "flows.extref.recordId",
                &record.record_id,
                true,
                false,
            ))
            .children(field.map(|field| fact("flows.extref.field", field, true, true)))
    }

    fn body(&self, target: &Target, record: &Record, cx: &Context<Self>) -> Div {
        let paint = cx.paint();
        let field = target.field.as_deref().or(record.field.as_deref());
        let link: Option<String> = record.href.clone();
        // A link of another system is opened only where it is a safe one, as the server keeps them.
        let link = link.filter(|link| link.starts_with("https://"));
        let system = [("system", (&record.system_name).into())];
        let there = cx.text_with("flows.extref.openInSystem", &system);
        let actions = row()
            .flex_wrap()
            .gap(px(10.))
            .children(link.map(|link| {
                button("open-record")
                    .primary()
                    .icon(glyph("open_in_new"))
                    .label(there)
                    .on_click(move |_, window, cx| open_link(&link, window, cx))
                    .named("open-record")
            }))
            .children(record.correlation_id.clone().map(|id| {
                let route = Route::of(["flows", "traces"]).with("correlation", id);
                button("open-trace")
                    .label(cx.text("flows.extref.viewTrace"))
                    .on_click(move |_, window, cx| open(route.clone(), window, cx))
                    .named("open-trace")
            }));
        let is_empty = self.status.read(cx).value().trim().is_empty();
        let save = cx.listener(|this, _, window, cx| this.save(window, cx));
        let form = column()
            .gap(px(8.))
            .pt(px(12.))
            .border_t_1()
            .border_color(paint.outline_variant)
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(cx.text("flows.extref.refreshLabel")),
            )
            .child(
                row()
                    .gap(px(8.))
                    .child(div().flex_1().child(typed("record-status", &self.status, cx)))
                    .child(
                        button("save-status")
                            .primary()
                            .loading(self.saving)
                            .disabled(is_empty)
                            .label(cx.text(if self.saving {
                                "flows.extref.refreshing"
                            } else {
                                "flows.extref.refreshSubmit"
                            }))
                            .on_click(save)
                            .named("save-status"),
                    ),
            )
            .children(self.is_saved.then(|| {
                quiet(cx.text("flows.extref.statusUpdated"), cx)
                    .relative()
                    .named("status-saved")
            }));
        card(cx).p(px(20.)).child(
            column()
                .gap(px(14.))
                .child(
                    column()
                        .gap(px(4.))
                        .px(px(14.))
                        .py(px(12.))
                        .rounded(px(12.))
                        .bg(paint.surface_container)
                        .child(quiet(cx.text("flows.extref.statusHeading"), cx).text_size(px(12.)))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .child(record.status_as_of_text.clone()),
                        ),
                )
                .child(quiet(cx.text("flows.extref.noCopyNotice"), cx))
                .child(self.facts(record, field, cx))
                .child(actions)
                .child(form),
        )
    }

    /// Why the record cannot be shown.
    fn refused(&self, reason: Option<&str>, cx: &Context<Self>) -> Div {
        let paint = cx.paint();
        let reason = format!("flows.extref.reason.{}", reason.unwrap_or("unreadable"));
        row()
            .relative()
            .items_start()
            .gap(px(12.))
            .p(px(16.))
            .rounded(px(12.))
            .bg(paint.error_container)
            .text_color(paint.on_error_container)
            .child(symbol("error").size(px(20.)))
            .child(
                column()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(cx.text("flows.extref.unavailableTitle")),
                    )
                    .child(cx.text(&reason)),
            )
            .named("record-refused")
    }
}

impl Render for RecordPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(target) = &self.target else {
            let words = cx.text("flows.extref.invalidRoute");
            let name = cx.text("flows.extref.title");
            let wrong = div().text_color(cx.paint().error).child(words);
            return page(narrow().child(self.head(name, cx)).child(wrong));
        };
        let record = self.answer.ready().and_then(|it| it.reference.as_ref());
        // Only the first answer is put into the field: what the person writes there afterwards stays.
        if !self.is_filled
            && let Some(record) = record
        {
            let status = record.last_seen_status.clone().unwrap_or_default();
            self.is_filled = true;
            self.status
                .update(cx, |field, cx| field.set_value(status, window, cx));
        }
        let name = record.map_or_else(
            || cx.text("flows.extref.title"),
            |record| record.display_label.clone().into(),
        );
        let head = self.head(name, cx);
        let field = target.field.as_deref();
        let body = match &self.answer {
            Loaded::Waiting => waiting_rows(5).into_any_element(),
            Loaded::Failed(error) => {
                let again = cx.listener(|this, _, _, cx| {
                    this.answer = Loaded::Waiting;
                    this.read(cx);
                    cx.notify();
                });
                failed(error, again, cx).into_any_element()
            }
            Loaded::Ready(answer) => match (&answer.reference, &answer.resolution) {
                (Some(record), resolution) if resolution.status != "unavailable" => column()
                    .gap(px(16.))
                    .children(
                        target
                            .is_cited
                            .then(|| self.cited(record, field.or(record.field.as_deref()), cx)),
                    )
                    .child(self.body(target, record, cx))
                    .named("record")
                    .into_any_element(),
                (_, resolution) => self
                    .refused(resolution.reason.as_deref(), cx)
                    .into_any_element(),
            },
        };
        page(narrow().child(head).child(body))
    }
}
