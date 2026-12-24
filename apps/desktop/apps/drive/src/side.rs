//! The list on the left: the New button, the places, the shared drives, and how much of the storage is used.

use crate::{
    Drive,
    file::File,
    files::Dragged,
    go,
    listing::natural,
    menus,
    place::{PLACES, Place},
};
use gpui::{AnyElement, Context, Div, IntoElement, SharedString, div, prelude::*, px};
use gpui_component::{button::ButtonVariants, menu::DropdownMenu, scroll::ScrollableElement};
use ows_ui::{
    Named, Paints, Words, Workspace,
    parts::{
        column, glyph, row, side, side_button, side_head, side_row, side_row_button, small_button,
        symbol,
    },
    when,
};

impl Drive {
    pub fn draw_side(&self, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let new = div().relative().named("new").child(
            small_button("new")
                .primary()
                .icon(glyph("add").size(px(18.)))
                .label(cx.text("drive.new"))
                .dropdown_menu(move |menu, window, cx| menus::new_files(menu, &view, window, cx)),
        );
        let mut entries: Vec<AnyElement> = vec![];
        // The Office's own places are there where it is.
        let office = Workspace::of(cx).has("office");
        let places = PLACES.into_iter().enumerate().flat_map(|(group, places)| {
            let places = places.iter().enumerate();
            places.map(move |(at, (name, icon))| (group > 0 && at == 0, *name, *icon))
        });
        for (begins, name, icon) in places {
            let place = Place::named(name);
            if matches!(place, Place::Kind(_)) && !office {
                continue;
            }
            // A little room tells one group from the next.
            if begins {
                entries.push(div().h(px(11.)).flex_none().into_any_element());
            }
            let open = self.is_open(&place);
            let text = if name == "files" || name == "home" {
                format!("drive.page.{name}")
            } else if name == "shared-drives" {
                "drive.page.projects".to_owned()
            } else {
                format!("drive.page.{name}")
            };
            let to = place.clone();
            let mut entry = side_row(name, open, cx)
                .child(symbol(icon).size(px(18.)))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .child(ows_ui::cut::cut(cx.text(&text))),
                )
                .on_click(cx.listener(move |_, _, window, cx| go(&to, window, cx)));
            if place == Place::Drives {
                let icon = if self.drives_shown {
                    "keyboard_arrow_down"
                } else {
                    "chevron_right"
                };
                let label = if self.drives_shown {
                    "drive.collapse"
                } else {
                    "drive.expand"
                };
                entry = entry.child(
                    side_row_button("unfold", icon, cx.text(label), open, cx)
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.drives_shown = !this.drives_shown;
                            cx.notify();
                        }))
                        .named("unfold"),
                );
            }
            if place == Place::Mine {
                let ground = cx.paint().chrome_selected;
                entry = entry
                    .drag_over::<Dragged>(move |entry, _, _, _| entry.bg(ground))
                    .on_drop(cx.listener(|this, dragged: &Dragged, window, cx| {
                        this.move_to(dragged.files.clone(), None, window, cx);
                    }));
            }
            if place == Place::Trash {
                let ground = cx.paint().chrome_selected;
                entry = entry
                    .drag_over::<Dragged>(move |entry, _, _, _| entry.bg(ground))
                    .on_drop(cx.listener(|this, dragged: &Dragged, window, cx| {
                        this.trash(dragged.files.clone(), window, cx);
                    }));
            }
            entries.push(entry.named(format!("place {name}")).into_any_element());
            if place == Place::Drives && self.drives_shown {
                entries.extend(self.drives().map(|drive| self.draw_drive(drive, cx)));
            }
        }
        let settings = side_button("preferences", "settings", cx.text("drive.settings"), cx)
            .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx)))
            .named("preferences");
        side(cx)
            .child(side_head(
                cx.text("drive.name"),
                row().flex_none().gap(px(4.)).child(settings).child(new),
            ))
            .child(
                div().flex_1().min_h_0().child(
                    column()
                        .size_full()
                        .overflow_y_scrollbar()
                        .gap(px(1.))
                        .pb(px(12.))
                        .children(entries),
                ),
            )
            .children(self.draw_storage(cx))
    }

    /// The shared drives the person is in, by name.
    pub fn drives(&self) -> impl Iterator<Item = &File> {
        let mut drives: Vec<&File> = self
            .files()
            .into_iter()
            .flat_map(|files| files.kept())
            .filter(|file| file.is_drive())
            .collect();
        drives.sort_by(|a, b| natural(&a.name, &b.name));
        drives.into_iter()
    }

    fn draw_drive(&self, drive: &File, cx: &mut Context<Self>) -> AnyElement {
        let place = Place::Folder(drive.id.clone());
        let (open, id) = (self.is_open(&place), drive.id.clone());
        let ground = cx.paint().chrome_selected;
        side_row(SharedString::from(drive.id.clone()), open, cx)
            // Its icon stands under the first letter of what it belongs to.
            .ml(px(34.))
            .child(symbol("folder_shared").size(px(18.)))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .child(ows_ui::cut::cut(drive.name.clone())),
            )
            .on_click(cx.listener(move |_, _, window, cx| go(&place, window, cx)))
            .when(drive.capabilities.can_create_child, |row| {
                row.drag_over::<Dragged>(move |row, _, _, _| row.bg(ground))
                    .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                        this.move_to(dragged.files.clone(), Some(id.clone()), window, cx);
                    }))
            })
            .named(format!("drive {}", drive.name))
            .into_any_element()
    }

    /// Whether a place is the open one, or holds the folder that is.
    fn is_open(&self, place: &Place) -> bool {
        if self.place == *place {
            return true;
        }
        let Some(folder) = self.folder() else {
            return false;
        };
        let top = self
            .files()
            .and_then(|files| files.path(folder).last())
            .unwrap_or(folder);
        match place {
            Place::Folder(id) => top.id == *id,
            Place::Drives => top.is_drive() && !self.drives_shown,
            Place::Shared => folder.is_shared(),
            Place::Mine => !top.is_drive() && !folder.is_shared(),
            _ => false,
        }
    }

    fn draw_storage(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let storage = self.storage.ready()?;
        let most = storage.effective_quota_bytes;
        if most <= 0. {
            return None;
        }
        let part = (storage.used_bytes / most * 100.) as f32;
        let used = [
            ("used", when::size(storage.used_bytes as i64).into()),
            ("quota", when::size(most as i64).into()),
        ];
        let ink = cx.paint().on_chrome;
        Some(
            column()
                .id("storage-used")
                .role(gpui::Role::Button)
                .relative()
                .flex_none()
                .gap(px(6.))
                .mx(px(8.))
                .mb(px(12.))
                .p(px(8.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|storage| storage.bg(cx.paint().chrome_hover))
                .child(
                    div()
                        .w_full()
                        .h(px(4.))
                        .rounded_full()
                        .bg(ink.opacity(0.2))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .w(gpui::relative((part / 100.).clamp(0.02, 1.)))
                                .bg(if part > 90. { cx.paint().warning } else { ink }),
                        ),
                )
                .child(
                    row()
                        .text_size(px(12.))
                        .opacity(0.8)
                        .child(cx.text_with("drive.storageUsed", &used)),
                )
                .on_click(cx.listener(|_, _, window, cx| go(&Place::Storage, window, cx)))
                .named("storage-used")
                .into_any_element(),
        )
    }
}
