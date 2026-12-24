//! The lists beside the person's own contacts: who they are often in touch with, whom else they were in touch with,
//! the organization, its shared contacts, what may be the same person twice, and the trash.

use crate::known::{Contact, Pair};
use crate::{
    Contacts, Place, facts,
    lines::{FACE, cell, face_or_box, lead, line, names, ringed, share},
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, SharedString, Stateful, Window, div,
    prelude::*, px, uniform_list,
};
use gpui_component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    scroll::ScrollableElement,
};
use ows_api::contacts::{
    ContactMerge, ContactMergeInput, DuplicatesDismiss, DuplicatesDismissInput, OtherDismiss,
    OtherDismissInput, OtherPromote, OtherPromoteInput,
};
use ows_ui::cut::cut;
use ows_ui::{
    Calls, Loaded, Named, Paints, When, Words, Workspace, open_link,
    parts::{
        avatar, banner, card, column, empty, failed, glyph, quiet, row, small_button, toast,
        toast_problem, waiting_rows,
    },
    people::person,
    pick::small_choice_button,
};
use std::ops::Range;

/// How wide the ways to save somebody or to leave them out are together.
const TOOLS: f32 = 220.;
/// How wide the last column is, which holds the way to save somebody.
const ADD: f32 = 140.;

/// A list as far as it is read: what waits or failed is drawn here, and the rest by `ready`.
fn read_or<T>(
    loaded: &Loaded<T>,
    cx: &mut Context<Contacts>,
    ready: impl FnOnce(&T, &mut Context<Contacts>) -> AnyElement,
) -> AnyElement {
    match loaded {
        Loaded::Waiting => waiting_rows(8).into_any_element(),
        Loaded::Failed(error) => {
            failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
        }
        Loaded::Ready(value) => ready(value, cx),
    }
}

/// A person's line in one of these lists: the face, the name and the cells of the columns.
fn person_line(
    id: &str,
    name: &str,
    face: impl IntoElement,
    cells: Vec<(f32, String)>,
    open: bool,
    cx: &App,
) -> Stateful<Div> {
    let quiet = cx.paint().on_surface_variant;
    line(id, name, open, 44., cx)
        .child(
            div()
                .flex_none()
                .size(px(FACE))
                .child(ringed(face, open, cx)),
        )
        .child(cell(share::NAME, name.to_owned()))
        .children(
            cells
                .into_iter()
                .map(|(share, text)| cell(share, text).text_color(quiet)),
        )
}

fn together(parts: [Option<String>; 2], between: &str) -> String {
    let parts: Vec<_> = parts
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    parts.join(between)
}
/// How a contact is told apart from another: its addresses, or its number.
pub fn reach(contact: &Contact) -> String {
    if contact.emails.is_empty() {
        contact
            .phones
            .first()
            .map(|phone| phone.value.clone())
            .unwrap_or_default()
    } else {
        contact.emails.join(" \u{b7} ")
    }
}
pub fn reasons(reasons: &[String], cx: &App) -> SharedString {
    let fields: Vec<_> = reasons
        .iter()
        .map(|field| {
            cx.text(match field.as_str() {
                "email" => "contacts.email",
                "phone" => "contacts.phone",
                _ => "contacts.person",
            })
        })
        .collect();
    cx.text_with("contacts.match", &[("fields", fields.join(", ").into())])
}

impl Contacts {
    fn shows(&self, id: &str) -> bool {
        self.shown.as_ref().is_some_and(|shown| shown.id() == id)
    }
    fn promote(&mut self, id: String, window: &Window, cx: &mut Context<Self>) {
        let input = OtherPromoteInput { id };
        cx.call_in::<OtherPromote>(window, input, |this, answer, window, cx| match answer {
            Ok(_) => {
                toast(cx.text("contacts.promoted"), window, cx);
                this.read(cx);
            }
            Err(error) => toast_problem(&error, window, cx),
        });
    }

    pub(crate) fn draw_frequent(&self, cx: &mut Context<Self>) -> AnyElement {
        read_or(&self.frequent, cx, |people, cx| {
            if people.is_empty() {
                return empty("star", cx.text("contacts.noFrequent"), None, cx)
                    .named("empty")
                    .into_any_element();
            }
            // Beside somebody who is open there is room for the address alone.
            let narrow = self.shown.is_some();
            let columns = [
                (share::EMAIL, "contacts.email"),
                (share::PHONE, "contacts.phone"),
                (share::WORK, "contacts.titleCompany"),
            ];
            let columns = columns[..if narrow { 1 } else { 3 }].iter();
            let columns = columns.map(|(share, text)| (*share, cx.text(text)));
            let head = names(None, columns.collect::<Vec<_>>(), cx).child(
                div()
                    .flex_none()
                    .w(px(ADD))
                    .child(cx.text("contacts.labels")),
            );
            let rows: Vec<_> = people
                .iter()
                .map(|one| {
                    let mut cells = vec![
                        (share::EMAIL, one.email.clone()),
                        (share::PHONE, one.phone.clone().unwrap_or_default()),
                        (
                            share::WORK,
                            together([one.title.clone(), one.company.clone()], ", "),
                        ),
                    ];
                    if narrow {
                        cells.truncate(1);
                    }
                    let face = avatar(one.name.clone(), one.photo.clone(), 32.);
                    let (id, saved, other) = (one.id.clone(), one.saved, one.id.clone());
                    let shown = if saved {
                        id.clone()
                    } else {
                        format!("other:{id}")
                    };
                    // Those who are saved have their labels where the others have the way to save them.
                    let last = if saved {
                        div()
                            .truncate()
                            .text_color(cx.paint().on_surface_variant)
                            .child(cut(self.label_names(one.label_ids.as_ref())))
                    } else {
                        row().ml(px(-8.)).child(self.draw_add(other, &one.name, cx))
                    };
                    person_line(&one.id, &one.name, face, cells, self.shows(&shown), cx)
                        .child(div().flex_none().w(px(ADD)).child(last))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if saved {
                                this.open_contact(&id, cx);
                            } else {
                                this.open_card(&shown, cx);
                            }
                        }))
                        .named(format!("frequent {}", one.name))
                })
                .collect();
            under(head, rows)
        })
    }

    fn draw_add(&self, id: String, name: &str, cx: &mut Context<Self>) -> Button {
        small_button("add")
            .ghost()
            .icon(glyph("person_add").size(px(16.)))
            .label(cx.text("contacts.add"))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.promote(id.clone(), window, cx);
            }))
            .named(format!("add {name}"))
    }

    pub(crate) fn draw_others(&self, cx: &mut Context<Self>) -> AnyElement {
        read_or(&self.others, cx, |others, cx| {
            let off = (!others.auto_capture_enabled)
                .then(|| banner("info", cx.text("contacts.captureOff"), cx).named("capture-off"));
            let rows: Vec<_> = others
                .contacts
                .iter()
                .map(|one| {
                    let name = if one.name.is_empty() {
                        &one.email
                    } else {
                        &one.name
                    };
                    let shown = format!("other:{}", one.id);
                    let reach = if one.email.is_empty() {
                        one.phone.clone().unwrap_or_default()
                    } else {
                        one.email.clone()
                    };
                    let face = avatar(name.clone(), None::<String>, 32.);
                    let (added, dismissed) = (one.id.clone(), one.id.clone());
                    let cells = vec![(share::EMAIL, reach)];
                    let tools = row()
                        .flex_none()
                        .w(px(TOOLS))
                        .justify_end()
                        .gap(px(4.))
                        .child(self.draw_add(added, name, cx))
                        .child(
                            small_button("dismiss")
                                .ghost()
                                .label(cx.text("contacts.dismiss"))
                                .on_click(cx.listener(move |_, _, window, cx| {
                                    cx.stop_propagation();
                                    let input = OtherDismissInput {
                                        id: dismissed.clone(),
                                    };
                                    cx.call_in::<OtherDismiss>(
                                        window,
                                        input,
                                        |this, answer, window, cx| match answer {
                                            Ok(_) => {
                                                toast(
                                                    cx.text("contacts.otherDismissed"),
                                                    window,
                                                    cx,
                                                );
                                                this.read(cx);
                                            }
                                            Err(error) => toast_problem(&error, window, cx),
                                        },
                                    );
                                }))
                                .named(format!("dismiss {name}")),
                        );
                    person_line(&one.id, name, face, cells, self.shows(&shown), cx)
                        .child(tools)
                        .on_click(cx.listener(move |this, _, _, cx| this.open_card(&shown, cx)))
                        .named(format!("other {name}"))
                })
                .collect();
            let none = rows.is_empty();
            column()
                .size_full()
                .children(off)
                .child(lead(cx.text("contacts.otherLead"), cx))
                .child(if none {
                    empty("person_add", cx.text("contacts.noOthers"), None, cx)
                        .named("empty")
                        .into_any_element()
                } else {
                    let columns = [(share::EMAIL, cx.text("contacts.email"))];
                    let head = names(None, columns, cx);
                    under(head.child(div().flex_none().w(px(TOOLS))), rows)
                })
                .into_any_element()
        })
    }

    pub(crate) fn draw_directory(&self, cx: &mut Context<Self>) -> AnyElement {
        read_or(&self.directory, cx, |read, cx| {
            let this = cx.entity();
            let everywhere = (None, cx.text("contacts.allDepartments"));
            let departments = std::iter::once(everywhere)
                .chain(read.departments.iter().map(|one| {
                    (
                        Some(one.id.clone()),
                        SharedString::from(one.display_path.clone()),
                    )
                }))
                .collect();
            let every_group = (None, cx.text("contacts.allGroups"));
            let groups = std::iter::once(every_group)
                .chain(read.groups.iter().map(|one| {
                    let name = format!("{} ({})", one.name, one.member_count);
                    (Some(one.id.clone()), SharedString::from(name))
                }))
                .collect();
            let (by_department, by_group) = (this.clone(), this);
            let filters = row()
                .flex_none()
                .gap(px(8.))
                .px(px(16.))
                .py(px(8.))
                .children((!read.departments.is_empty()).then(|| {
                    small_choice_button(
                        "department",
                        &self.department,
                        departments,
                        move |choice, _, cx| {
                            by_department.update(cx, |this, cx| {
                                this.department = choice;
                                this.read_place(cx);
                                cx.notify();
                            });
                        },
                    )
                }))
                .children(self.department.is_some().then(|| {
                    div().relative().named("below").child(
                        Checkbox::new("below")
                            .label(cx.text("contacts.below"))
                            .checked(self.below)
                            .on_change(cx.listener(|this, on: &bool, _, cx| {
                                this.below = *on;
                                this.read_place(cx);
                                cx.notify();
                            })),
                    )
                }))
                .child(small_choice_button(
                    "group",
                    &self.group,
                    groups,
                    move |choice, _, cx| {
                        by_group.update(cx, |this, cx| {
                            this.group = choice;
                            this.read_place(cx);
                            cx.notify();
                        });
                    },
                ));
            let restricted = read
                .restricted
                .then(|| banner("lock", cx.text("contacts.restricted"), cx).named("restricted"));
            let list = if read.entries.is_empty() {
                empty("group", cx.text("contacts.noMembers"), None, cx)
                    .named("empty")
                    .into_any_element()
            } else {
                uniform_list(
                    "directory",
                    read.entries.len(),
                    cx.processor(|this: &mut Self, range: Range<usize>, _, cx| {
                        let many = this.directory.ready().map_or(0, |read| read.entries.len());
                        if range.end + 20 > many {
                            this.read_more(cx);
                        }
                        range
                            .filter_map(|at| this.draw_member(at, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll)
                .size_full()
                .into_any_element()
            };
            let columns = [
                (share::EMAIL, cx.text("contacts.email")),
                (share::WORK, cx.text("contacts.department")),
            ];
            let columns = columns
                .into_iter()
                .take(if self.shown.is_some() { 1 } else { 2 });
            let head = (!read.entries.is_empty()).then(|| names(None, columns, cx));
            column()
                .size_full()
                .children(restricted)
                .child(filters)
                .children(head)
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(list)
                        .vertical_scrollbar(&self.scroll),
                )
                .into_any_element()
        })
    }
    fn draw_member(&self, at: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let one = self.directory.ready()?.entries.get(at)?;
        let email = one.email.clone().unwrap_or_default();
        // The path begins at the organization: the first stroke says nothing.
        let path = one.department_path.as_deref();
        let path = path.map(|path| path.trim_start_matches('/').to_owned());
        let work = together([path, one.title.clone()], " \u{b7} ");
        let mut cells = vec![(share::EMAIL, email), (share::WORK, work)];
        if self.shown.is_some() {
            cells.truncate(1);
        }
        let face = person(&one.id, one.name.clone(), one.picture.clone(), 32., cx);
        let id = one.id.clone();
        let line = person_line(&one.id, &one.name, face, cells, self.shows(&id), cx)
            .on_click(cx.listener(move |this, _, _, cx| this.open_card(&id, cx)))
            .named(format!("member {}", one.name));
        Some(line.into_any_element())
    }

    pub(crate) fn draw_external(&self, cx: &mut Context<Self>) -> AnyElement {
        read_or(&self.external, cx, |(people, _), cx| {
            let manage = Workspace::of(cx).me.administers().then(|| {
                small_button("manage")
                    .label(cx.text("contacts.manage"))
                    .on_click(|_, window, cx| {
                        open_link("#/admin/p/contacts.external", window, cx);
                    })
                    .named("manage")
            });
            let head = row()
                .flex_none()
                .justify_between()
                .pr(px(16.))
                .child(lead(cx.text("contacts.externalLead"), cx))
                .children(manage);
            let rows: Vec<_> = people
                .iter()
                .map(|one| {
                    let shown = format!("external:{}", one.id);
                    let mut cells = vec![
                        (
                            share::EMAIL,
                            one.emails.first().cloned().unwrap_or_default(),
                        ),
                        (
                            share::WORK,
                            together([one.company.clone(), one.title.clone()], " \u{b7} "),
                        ),
                    ];
                    if self.shown.is_some() {
                        cells.truncate(1);
                    }
                    let face = avatar(one.name.full.clone(), None::<String>, 32.);
                    let name = &one.name.full;
                    person_line(&one.id, name, face, cells, self.shows(&shown), cx)
                        .on_click(cx.listener(move |this, _, _, cx| this.open_card(&shown, cx)))
                        .named(format!("external {}", one.name.full))
                })
                .collect();
            let more = self
                .external
                .ready()
                .is_some_and(|(_, next)| next.is_some());
            let list = if rows.is_empty() {
                empty("language", cx.text("contacts.noExternal"), None, cx)
                    .named("empty")
                    .into_any_element()
            } else {
                let columns = [
                    (share::EMAIL, cx.text("contacts.email")),
                    (share::WORK, cx.text("contacts.titleCompany")),
                ];
                let columns = columns
                    .into_iter()
                    .take(if self.shown.is_some() { 1 } else { 2 });
                under(names(None, columns, cx), rows)
            };
            column()
                .size_full()
                .child(head)
                .child(list)
                .children(more.then(|| self.draw_more(cx)))
                .into_any_element()
        })
    }
    fn draw_more(&self, cx: &mut Context<Self>) -> Div {
        row().flex_none().justify_center().p(px(8.)).child(
            small_button("more")
                .label(cx.text("contacts.loadMore"))
                .on_click(cx.listener(|this, _, _, cx| this.read_more(cx)))
                .named("more"),
        )
    }

    pub(crate) fn draw_fix(&self, cx: &mut Context<Self>) -> AnyElement {
        read_or(&self.pairs, cx, |pairs, cx| {
            if pairs.is_empty() {
                return empty("merge", cx.text("contacts.noDuplicates"), None, cx)
                    .named("empty")
                    .into_any_element();
            }
            let all = row()
                .flex_none()
                .justify_between()
                .px(px(16.))
                .py(px(12.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(cx.text("contacts.duplicates")),
                )
                .child(
                    small_button("merge-all")
                        .primary()
                        .label(cx.text("contacts.mergeAll"))
                        .on_click(cx.listener(|this, _, window, cx| this.ask_merge_all(window, cx)))
                        .named("merge-all"),
                );
            let pairs = pairs.iter().map(|pair| self.draw_pair(pair, cx));
            let pairs: Vec<_> = pairs.collect();
            column()
                .size_full()
                .child(all)
                .child(
                    div().flex_1().min_h_0().child(
                        column()
                            .size_full()
                            .overflow_y_scrollbar()
                            .gap(px(12.))
                            .px(px(16.))
                            .pb(px(16.))
                            .children(pairs),
                    ),
                )
                .into_any_element()
        })
    }
    fn draw_pair(&self, pair: &Pair, cx: &mut Context<Self>) -> AnyElement {
        let hovered = cx.paint().state_hover;
        let side = |one: &Contact, cx: &mut Context<Self>| {
            let id = one.id.clone();
            row()
                .id(SharedString::from(id.clone()))
                .flex_1()
                .min_w_0()
                .gap(px(12.))
                .p(px(8.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|side| side.bg(hovered))
                .child(avatar(one.name.full.clone(), one.photo.clone(), 36.))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(cut(one.name.full.clone())),
                        )
                        .child(quiet(reach(one), cx).truncate()),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_contact(&id, cx)))
        };
        let (dismissed, merged) = (pair.clone(), pair.clone());
        let name = &pair.duplicate.name.full;
        card(cx)
            .relative()
            .flex_none()
            .p(px(8.))
            .gap(px(8.))
            .child(
                row()
                    .gap(px(8.))
                    .child(side(&pair.primary, cx))
                    .child(side(&pair.duplicate, cx)),
            )
            .child(
                row()
                    .pl(px(8.))
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(quiet(reasons(&pair.reasons, cx), cx).truncate()),
                    )
                    .child(
                        small_button(SharedString::from(format!("dismiss {}", pair.duplicate.id)))
                            .ghost()
                            .label(cx.text("contacts.dismiss"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.dismiss_pair(&dismissed, window, cx);
                            }))
                            .named(format!("dismiss-pair {name}")),
                    )
                    .child(
                        small_button(SharedString::from(format!("merge {}", pair.duplicate.id)))
                            .label(cx.text("contacts.mergeShort"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.merge_pair(&merged.primary, &merged.duplicate, window, cx);
                            }))
                            .named(format!("merge-pair {name}")),
                    ),
            )
            .named(format!("pair {name}"))
            .into_any_element()
    }
    fn dismiss_pair(&mut self, pair: &Pair, window: &Window, cx: &mut Context<Self>) {
        let input = DuplicatesDismissInput {
            contacts: vec![facts::named(&pair.primary), facts::named(&pair.duplicate)],
        };
        cx.call_in::<DuplicatesDismiss>(window, input, |this, answer, window, cx| match answer {
            Ok(_) => {
                toast(cx.text("contacts.dismissed"), window, cx);
                this.read(cx);
            }
            Err(error) => toast_problem(&error, window, cx),
        });
    }
    pub(crate) fn merge_pair(
        &mut self,
        kept: &Contact,
        duplicate: &Contact,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let input = ContactMergeInput {
            keep: kept.id.clone(),
            keep_version: kept.version,
            duplicate: duplicate.id.clone(),
            duplicate_version: duplicate.version,
        };
        let gone = vec![facts::named(duplicate)];
        cx.call_in::<ContactMerge>(
            window,
            input,
            move |this, answer, window, cx| match answer {
                Ok(_) => this.say_undo("contacts.merged", gone, window, cx),
                Err(error) => toast_problem(&error, window, cx),
            },
        );
    }

    pub(crate) fn draw_trash(&self, cx: &mut Context<Self>) -> AnyElement {
        read_or(&self.trash, cx, |rows, cx| {
            let query = self.query.to_lowercase();
            let shown: Vec<_> = rows
                .iter()
                .filter(|row| row.contact.name.full.to_lowercase().contains(&query))
                .collect();
            if shown.is_empty() {
                return empty(
                    "delete",
                    cx.text("contacts.trashEmpty"),
                    Some(cx.text("contacts.retention")),
                    cx,
                )
                .named("empty")
                .into_any_element();
            }
            let ids: Vec<_> = shown.iter().map(|row| row.contact.id.clone()).collect();
            let every = self.chosen.len() == ids.len();
            let head = row()
                .flex_none()
                .h(px(44.))
                .px(px(16.))
                .gap(px(8.))
                .border_b_1()
                .border_color(cx.paint().outline_variant)
                .child(
                    row().flex_none().w(px(FACE)).justify_center().child(
                        div().relative().named("choose-all").child(
                            Checkbox::new("choose-all")
                                .accessibility_label(cx.text("contacts.selectAll"))
                                .checked(every)
                                .indeterminate(!self.chosen.is_empty() && !every)
                                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                                    this.chosen = if *on {
                                        ids.iter().cloned().collect()
                                    } else {
                                        Default::default()
                                    };
                                    cx.notify();
                                })),
                        ),
                    ),
                )
                .map(|head| {
                    if self.chosen.is_empty() {
                        head.child(
                            div()
                                .flex_1()
                                .child(quiet(cx.text("contacts.retention"), cx)),
                        )
                        .child(
                            small_button("empty-trash")
                                .label(cx.text("contacts.emptyTrash"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let rows = this.trash.ready().into_iter().flatten();
                                    let all = rows.map(|row| facts::named(&row.contact));
                                    this.ask_purge(all.collect(), window, cx);
                                }))
                                .named("empty-trash"),
                        )
                    } else {
                        head.child(
                            small_button("recover")
                                .label(cx.text("contacts.recover"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let people = this.chosen_people();
                                    let people = people.iter().map(facts::named).collect();
                                    this.change_trash(people, "recover", window, cx);
                                }))
                                .named("recover"),
                        )
                        .child(
                            small_button("purge")
                                .danger()
                                .label(cx.text("contacts.purge"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let people = this.chosen_people();
                                    let people = people.iter().map(facts::named).collect();
                                    this.ask_purge(people, window, cx);
                                }))
                                .named("purge"),
                        )
                    }
                });
            let rows: Vec<_> = shown
                .into_iter()
                .map(|row| {
                    let contact = &row.contact;
                    let name = contact.name.full.clone();
                    let reason = if row.reason == "merged" {
                        "contacts.wasMerged"
                    } else {
                        "contacts.wasDeleted"
                    };
                    let cells = [
                        cell(share::EMAIL, cx.text(reason)),
                        cell(share::PHONE, cx.short(row.deleted_at)),
                    ];
                    let cells = cells.map(|cell| cell.text_color(cx.paint().on_surface_variant));
                    let (id, one) = (contact.id.clone(), facts::named(contact));
                    let chosen = self.chosen.contains(&id);
                    let face = avatar(name.clone(), contact.photo.clone(), FACE);
                    // The whole line ticks its box.
                    let tick = Checkbox::new("choose").checked(chosen);
                    let tick = tick.accessibility_label(
                        cx.text_with("contacts.selectPerson", &[("name", (&name).into())]),
                    );
                    line(&contact.id, &name, chosen, 44., cx)
                        .child(face_or_box(face, div().child(tick), FACE, chosen))
                        .child(cell(share::NAME, name.clone()))
                        .children(cells)
                        .child(
                            small_button("recover-one")
                                .ghost()
                                .label(cx.text("contacts.recover"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.change_trash(vec![one.clone()], "recover", window, cx);
                                }))
                                .named(format!("recover {name}")),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.chosen.remove(&id) {
                                this.chosen.insert(id.clone());
                            }
                            cx.notify();
                        }))
                        .named(format!("trashed {name}"))
                })
                .collect();
            column()
                .size_full()
                .child(head)
                .child(scrolled(rows))
                .into_any_element()
        })
    }

    /// Whether the open list is the trash, where a click chooses.
    pub(crate) fn in_trash(&self) -> bool {
        self.place == Place::Trash
    }
}

/// The names of the columns, and the lines under them, which scroll.
fn under(head: Div, rows: Vec<impl IntoElement>) -> AnyElement {
    column()
        .size_full()
        .child(head)
        .child(scrolled(rows))
        .into_any_element()
}
fn scrolled(rows: Vec<impl IntoElement>) -> AnyElement {
    let rows = rows.into_iter();
    let rows = column()
        .size_full()
        .overflow_y_scrollbar()
        .py(px(4.))
        .children(rows);
    div().flex_1().min_h_0().child(rows).into_any_element()
}
