//! Where flows begin: a box to describe one in words, an empty one, one from a file, and the templates by what they
//! are for. A described flow is a proposal a model wrote; it is saved off, and runs only once a person turned it on.

mod templates;

use crate::{
    draw::{color_of, head, pill, searched},
    flow::{self, Plain},
    import,
};
use gpui::{
    AppContext, Context, Div, Entity, FontWeight, IntoElement, Render, Role, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::ButtonVariants,
    input::{Enter, InputEvent, InputState, Textarea, TextareaState},
    tooltip::Tooltip,
};
use ows_api::Capability;
use ows_api::automation::{FlowDraft, TemplateList};
use ows_ui::{
    CallError, Calls, Loaded, Named, Off, Paints, Words, Workspace,
    parts::{
        column, glyph, icon_button, lifted, quiet, row, small_button, symbol, toast_problem,
        waiting_rows,
    },
    pieces::{ground, middle, soft_tile, wash},
};
use serde_json::{Value, json};
use templates::{Approval, Template, topic_name};

const NEEDS: [&str; 9] = [
    "history", "effects", "source", "target", "state", "action", "schedule", "binding", "starter",
];

pub struct Discover {
    answer: Loaded<Value>,
    templates: Vec<Template>,
    approvals: Vec<Approval>,
    description: Entity<TextareaState>,
    search: Entity<InputState>,
    topic: Option<&'static str>,
    featured: usize,
    /// What is being made now: a template by its id, or the described flow as `draft`.
    making: Option<String>,
    /// Why the description did not become a flow.
    problem: Option<SharedString>,
    /// The template whose steps are shown.
    unfolded: Option<String>,
    _typed: [Subscription; 2],
}

impl Discover {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = cx.text("flows.describe.placeholder");
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(placeholder)
                .auto_grow(2, 8)
        });
        let placeholder = cx.text("flows.templates.search");
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let typed = [
            cx.subscribe(&description, |this, _, event, cx| {
                if let InputEvent::Change = event {
                    this.problem = None;
                    cx.notify();
                }
            }),
            cx.subscribe(&search, |_, _, event, cx| {
                if let InputEvent::Change = event {
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            answer: Loaded::Waiting,
            templates: vec![],
            approvals: vec![],
            description,
            search,
            topic: None,
            featured: 0,
            making: None,
            problem: None,
            unfolded: None,
            _typed: typed,
        };
        this.read(cx);
        this
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        cx.read::<Plain<TemplateList>>("", json!({}), |this, answer, cx| {
            if let Ok(answer) = &answer {
                let templates = answer["templates"].as_array().into_iter().flatten();
                this.templates = templates.map(|one| Template::read(one, cx)).collect();
            }
            this.answer.take(answer);
        });
        if Workspace::of(cx).has("approvals") {
            cx.work(
                |api| api.call_value(ows_api::approvals::TemplateStarters::ID, &json!({})),
                |this, answer, cx| {
                    let answer = answer.unwrap_or_default();
                    let starters = answer["starters"].as_array().into_iter().flatten();
                    this.approvals = starters.map(|one| Approval::read(one, cx)).collect();
                    cx.notify();
                },
            );
        }
    }

    /// Whether a model can write a flow here: `ready`, or why not.
    fn drafting(&self) -> &str {
        let answer = self.answer.ready();
        answer
            .and_then(|answer| answer["drafting"]["state"].as_str())
            .unwrap_or_default()
    }
    fn describe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.description.read(cx).value().trim().to_owned();
        if words.is_empty() || self.making.is_some() || self.drafting() != "ready" {
            return;
        }
        self.making = Some("draft".into());
        self.problem = None;
        cx.notify();
        let input = json!({ "description": words });
        cx.call_in::<Plain<FlowDraft>>(window, input, |this, answer, window, cx| match answer {
            Ok(draft) => {
                let name = draft["name"].as_str().unwrap_or_default();
                flow::create(
                    &draft["definition"],
                    name,
                    window,
                    cx,
                    |this: &mut Self, error, _, cx| {
                        this.refused(&error, cx);
                    },
                );
            }
            Err(error) => this.refused(&error, cx),
        });
    }
    fn refused(&mut self, error: &CallError, cx: &mut Context<Self>) {
        self.making = None;
        let needs = match error {
            CallError::Refused(refused) => refused.detail["draftNeeds"].as_str(),
            _ => None,
        };
        let needs = needs.filter(|needs| NEEDS.contains(needs));
        self.problem = Some(cx.text(&match (needs, error.code()) {
            (Some(needs), _) => format!("flows.describe.{needs}"),
            (_, "not_enabled") => "flows.describe.disabled".to_owned(),
            (_, "not_configured") => "flows.describe.unavailable".to_owned(),
            (_, "rate_limited" | "unavailable") => "flows.describe.busy".to_owned(),
            (_, "forbidden") => "flows.describe.forbidden".to_owned(),
            _ => "flows.describe.failed".to_owned(),
        }));
        cx.notify();
    }

    fn start(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let template = self.templates.iter().find(|one| one.id == id).cloned();
        let Some((definition, template)) =
            template.and_then(|template| Some((template.definition.clone()?, template)))
        else {
            return;
        };
        if self.making.is_some() {
            return;
        }
        self.making = Some(id.to_owned());
        cx.notify();
        flow::create(
            &definition,
            &template.name,
            window,
            cx,
            |this: &mut Self, error, window, cx| {
                this.making = None;
                toast_problem(&error, window, cx);
                cx.notify();
            },
        );
    }

    /// Why no flow is written from words here, where none is.
    fn refusal(&self, words: bool) -> Option<&'static str> {
        match self.drafting() {
            "ready" => None,
            "" if matches!(self.answer, Loaded::Waiting) => {
                words.then_some("flows.describe.checking")
            }
            "not_enabled" => Some("flows.describe.disabled"),
            _ => Some("flows.describe.unavailable"),
        }
    }

    /// What the page is for, and the field a flow is described in. Without a model the field is not there, and a sign
    /// after the title says why: that is for the administrators more than for whoever looks for a template.
    fn hero(&self, cx: &mut Context<Self>) -> Div {
        let words = !self.description.read(cx).value().trim().is_empty();
        let refused = self.refusal(words);
        let why = refused.filter(|_| !words).map(|refused| {
            let said = cx.text(refused);
            let label = said.clone();
            div()
                .id("not-described")
                .role(Role::Image)
                .aria_label(label)
                .tooltip(move |window, cx| Tooltip::new(said.clone()).build(window, cx))
                .text_color(cx.paint().on_surface_variant)
                .child(symbol("info").size(px(16.)))
        });
        let field = why.is_none().then(|| self.box_(words, refused, cx));
        let title = row()
            .justify_center()
            .gap(px(8.))
            .child(
                div()
                    .min_w_0()
                    .text_size(px(24.))
                    .line_height(px(32.))
                    .font_weight(FontWeight::BOLD)
                    .text_center()
                    .child(cx.text("flows.studio.hero")),
            )
            .children(why);
        column()
            .w_full()
            .max_w(px(720.))
            .mx_auto()
            .gap(px(20.))
            .child(title)
            .children(field)
    }
    fn box_(&self, words: bool, refused: Option<&str>, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let making = self.making.as_deref() == Some("draft");
        let examples = ["summary", "meeting", "schedule"].map(|example| {
            let text = cx.text(&format!("flows.example.{example}"));
            let label = cx.text(&format!("flows.example.{example}Label"));
            pill(format!("example {example}"), label, false, cx)
                .bg(paint.card)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let text = text.clone();
                    this.description.update(cx, |description, cx| {
                        description.set_value(text, window, cx)
                    });
                    window.focus(&gpui::Focusable::focus_handle(&this.description, cx), cx);
                    cx.notify();
                }))
        });
        let field = div()
            .relative()
            .on_action(cx.listener(|this, action: &Enter, window, cx| {
                if action.secondary {
                    this.describe(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                Textarea::new(&self.description)
                    .appearance(false)
                    .aria_label(cx.text("flows.describe.title"))
                    .off(making, cx),
            )
            .named("description");
        let make = small_button("describe")
            .primary()
            .icon(glyph("wand_stars"))
            .loading(making)
            .disabled(!words || self.drafting() != "ready")
            .label(cx.text(if making {
                "flows.describe.creating"
            } else {
                "flows.describe.create"
            }))
            .on_click(cx.listener(|this, _, window, cx| this.describe(window, cx)))
            .named("describe");
        let note = quiet(cx.text(refused.unwrap_or("flows.describe.note")), cx);
        column()
            .gap(px(12.))
            .child(
                column()
                    .p(px(12.))
                    .gap(px(8.))
                    .bg(paint.card)
                    .border_1()
                    .border_color(paint.card_outline)
                    .rounded(px(12.))
                    .shadow(lifted())
                    .child(field)
                    .children(self.problem.clone().map(|problem| {
                        row()
                            .items_start()
                            .gap(px(8.))
                            .px(px(8.))
                            .text_color(paint.error)
                            .child(symbol("error").size(px(18.)).flex_none())
                            .child(div().min_w_0().child(problem))
                    }))
                    .child(
                        row()
                            .gap(px(12.))
                            .pl(px(8.))
                            .child(note.flex_1().min_w_0())
                            .child(make),
                    ),
            )
            .when(!words, |box_| {
                let examples = row()
                    .justify_center()
                    .gap(px(8.))
                    .flex_wrap()
                    .children(examples);
                box_.child(examples)
            })
    }

    /// The template that is offered first, and how many are offered so in turn.
    fn first(&self) -> Option<(&Template, usize)> {
        let ready: Vec<_> = self
            .templates
            .iter()
            .filter(|one| one.definition.is_some())
            .collect();
        let all = if ready.is_empty() {
            self.templates.iter().collect()
        } else {
            ready
        };
        let template = *all.get(self.featured % all.len().max(1))?;
        Some((template, all.len()))
    }
    /// The same on a card: what it is for, what it joins, and one button.
    fn star(&self, cx: &mut Context<Self>) -> Option<Div> {
        let paint = cx.paint();
        let (template, many) = self.first()?;
        let id = template.id.clone();
        // The one that is offered because something waits for the person says why, and what it would look at.
        let is_for_you = template.id == "business-review";
        let label = if is_for_you {
            cx.text("flows.studio.personalReview")
        } else {
            topic_name(template.topics()[0], cx)
        };
        let lead = if is_for_you {
            cx.text("flows.studio.reviewReason")
        } else {
            template.lead.clone()
        };
        let steps = is_for_you.then(|| {
            let line = |icon, text: SharedString| {
                let icon = symbol(icon).size(px(16.)).flex_none();
                row()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .text_color(paint.on_surface_variant)
                    .child(icon)
                    .child(text)
            };
            let when = template.steps.first().cloned().unwrap_or_default();
            row()
                .flex_wrap()
                .gap_x(px(16.))
                .gap_y(px(4.))
                .child(line("schedule", when))
                .child(line("search", cx.text("flows.studio.reviewCheck")))
                .child(line("check", cx.text("flows.studio.reviewTask")))
                .child(line("pause_circle", cx.text("flows.studio.inactive")))
        });
        let arrows = [
            (
                "previous",
                "chevron_left",
                "flows.studio.previous",
                many - 1,
            ),
            ("next", "chevron_right", "flows.studio.next", 1),
        ];
        let arrows = arrows.map(|(name, icon, label, by)| {
            icon_button(name, icon, cx.text(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.featured = (this.featured + by) % many;
                    cx.notify();
                }))
                .named(name)
        });
        let kicker = row()
            .gap(px(6.))
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(paint.primary)
            .child(symbol(if is_for_you { "wand_stars" } else { "star" }).size(px(16.)))
            .child(label);
        let make = small_button("use-featured")
            .disabled(template.definition.is_none())
            .loading(self.making.as_ref() == Some(&id))
            .label(cx.text("flows.templates.use"))
            .on_click(cx.listener(move |this, _, window, cx| this.start(&id, window, cx)))
            .named("use-featured");
        let words = column()
            .flex_1()
            .min_w(px(320.))
            .gap(px(6.))
            .p(px(20.))
            .child(kicker)
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(template.name.clone()),
            )
            .child(div().text_color(paint.on_surface_variant).child(lead))
            .children(steps)
            .children(
                template
                    .definition
                    .is_none()
                    .then(|| self.lacks(template, cx)),
            )
            .child(row().pt(px(10.)).child(make));
        let turns = row()
            .absolute()
            .right(px(12.))
            .bottom(px(12.))
            .gap(px(4.))
            .children(arrows);
        let joins = template.definition.as_ref().map(|definition| {
            row()
                .justify_center()
                .min_w(px(280.))
                .px(px(32.))
                .self_stretch()
                .child(joined(definition, cx))
        });
        Some(
            row()
                .relative()
                .bg(paint.card)
                .border_1()
                .border_color(paint.card_outline)
                .rounded(px(12.))
                .child(words)
                .children(joins)
                .when(many > 1, |card| card.child(turns)),
        )
    }
}

impl Render for Discover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let failed = match &self.answer {
            Loaded::Failed(_) => Some(
                row()
                    .gap(px(12.))
                    .text_color(paint.error)
                    .child(cx.text("flows.templates.failed"))
                    .child(
                        small_button("retry")
                            .label(cx.text("flows.templates.retry"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.answer = Loaded::Waiting;
                                this.read(cx);
                                cx.notify();
                            }))
                            .named("retry"),
                    ),
            ),
            _ => None,
        };
        let waits = matches!(self.answer, Loaded::Waiting);
        let head = head(
            cx.text("flows.nav.discover"),
            vec![
                searched("search-templates", &self.search, cx).into_any_element(),
                begins(cx).into_any_element(),
            ],
            cx,
        );
        // What the list at the left and the rail leave, in cards that can be read.
        let room = f32::from(window.viewport_size().width) - 360.;
        let across = (room.min(1040.) / 300.).floor().clamp(1., 3.) as u16;
        let body = middle(1040.)
            .gap(px(24.))
            .children(failed)
            .children(self.star(cx))
            .child(self.templates(across, cx))
            .when(waits, |page| page.child(waiting_rows(6)));
        let band = div()
            .w_full()
            .p(px(28.))
            .pb(px(24.))
            .bg(wash(paint.primary_container, paint.content))
            .child(self.hero(cx));
        column().size_full().child(head).child(
            ground(cx).child(
                column()
                    .id("page")
                    .size_full()
                    .overflow_y_scroll()
                    .child(band.flex_none())
                    .child(body.flex_none()),
            ),
        )
    }
}

/// What a flow joins, large and on one line: what starts it, and its first steps.
fn joined(definition: &Value, cx: &gpui::App) -> Div {
    let paint = cx.paint();
    let marks = crate::words::marks(definition)
        .into_iter()
        .take(4)
        .enumerate();
    row().children(marks.map(|(at, icon)| {
        let line = div().w(px(28.)).h(px(2.)).bg(paint.outline_variant);
        row()
            .when(at > 0, |shown| shown.child(line))
            .child(soft_tile(icon, color_of(icon, cx), 56., cx))
    }))
}

/// The other ways a flow begins: from a file, and from nothing.
pub fn begins<V: 'static>(cx: &mut Context<V>) -> Div {
    let import = small_button("import")
        .icon(glyph("upload"))
        .label(cx.text("flows.import.button"))
        .on_click(cx.listener(|_, _, window, cx| import::ask(window, cx)))
        .named("import");
    let scratch = small_button("scratch")
        .primary()
        .icon(glyph("add"))
        .label(cx.text("flows.discover.scratch"))
        .on_click(cx.listener(|_, _, window, cx| from_nothing(window, cx)))
        .named("scratch");
    row().gap(px(8.)).child(import).child(scratch)
}

pub fn from_nothing<V: 'static>(window: &mut Window, cx: &mut Context<V>) {
    let title = cx.text("flows.discover.untitled");
    flow::create(
        &flow::empty(&title),
        &title,
        window,
        cx,
        |_: &mut V, error, window, cx| {
            toast_problem(&error, window, cx);
        },
    );
}
