//! What a group looks like: its own picture, else the faces of its members side by side, as far as the organization
//! lets the person see them, else its letter. The page's is `GroupAvatar` in `client-core/src/people/GroupCard.tsx`.

use crate::shared::*;
use ows_api::organization::{PeopleGet, PeopleGetInput, people_get::Member};
use ows_ui::{parts::avatar, people::person};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

#[derive(Clone)]
struct Face {
    id: String,
    name: String,
    picture: Option<String>,
}

/// The members' faces by the group, and by whom they were read: what one person may see is not shown to another.
static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Default::default);
type Known = HashMap<(String, String), Vec<Face>>;

/// How many cards one call answers.
const AT_ONCE: usize = 100;
/// How many members a picture holds.
const MOST: usize = 9;
/// How many stand in each row, for one to nine people.
const ROWS: [&[usize]; MOST] = [
    &[1],
    &[2],
    &[1, 2],
    &[2, 2],
    &[2, 3],
    &[3, 3],
    &[1, 3, 3],
    &[2, 3, 3],
    &[3, 3, 3],
];

fn reader(cx: &App) -> String {
    let workspace = Workspace::of(cx);
    format!("{} {}", workspace.api.address(), workspace.me.user.id)
}

/// Reads whose faces the groups show. A group whose members are not to be seen keeps its letter.
pub fn read<T: 'static>(
    groups: Vec<String>,
    cx: &mut Context<T>,
    then: impl FnOnce(&mut T, &mut Context<T>) + 'static,
) {
    if groups.is_empty() {
        return;
    }
    let reader = reader(cx);
    let work = move |api: Api| {
        for ids in groups.chunks(AT_ONCE) {
            let input = PeopleGetInput { ids: ids.to_vec() };
            for card in api.call::<PeopleGet>(&input)?.people {
                let mut faces = vec![];
                collect(card.members.unwrap_or_default(), &mut faces);
                let mut known = KNOWN.lock().unwrap();
                known.insert((reader.clone(), card.id), faces);
            }
        }
        Ok(())
    };
    // Without an answer the letters stay.
    cx.work(work, |this, _: Answer<()>, cx| then(this, cx));
}
/// The people of a card, also those who are in it through another group.
fn collect(members: Vec<Member>, faces: &mut Vec<Face>) {
    for member in members {
        if member.kind != "person" {
            let members = member.members.into_iter().flatten();
            collect(members.map(within).collect(), faces);
        } else if faces.iter().all(|face| face.id != member.id) {
            faces.push(Face {
                id: member.id,
                name: member.name,
                picture: member.picture,
            });
        }
    }
}
/// A member of a group in a group, which the contract leaves open.
fn within(value: Value) -> Member {
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    Member {
        kind: text("kind").unwrap_or_default(),
        id: text("id").unwrap_or_default(),
        name: text("name").unwrap_or_default(),
        picture: text("picture"),
        members: value["members"].as_array().cloned(),
        ..Default::default()
    }
}

/// The picture of somebody who is in a group that was read.
pub fn picture(id: &str, cx: &App) -> Option<String> {
    let reader = reader(cx);
    let known = KNOWN.lock().unwrap();
    let mut faces = known
        .iter()
        .filter(|((by, _), _)| *by == reader)
        .flat_map(|(_, faces)| faces);
    faces.find(|face| face.id == id)?.picture.clone()
}

/// A group on a square ground, as nobody's face is.
pub fn portrait(group: &Group, size: f32, cx: &App) -> AnyElement {
    let known = || {
        KNOWN
            .lock()
            .unwrap()
            .get(&(reader(cx), group.id.clone()))
            .cloned()
    };
    let faces = group.picture.is_none().then(known).flatten();
    let faces: Vec<_> = faces.into_iter().flatten().take(MOST).collect();
    let Some(rows) = faces.len().checked_sub(1).map(|at| ROWS[at]) else {
        return avatar(group.name.clone(), group.picture.clone(), size)
            .square()
            .into_any_element();
    };
    let across = match faces.len() {
        1 => 1.,
        2..=4 => 2.,
        _ => 3.,
    };
    let (edge, gap) = if size > 32. { (2.5, 2.) } else { (2., 1.5) };
    let cell = (size - edge * 2. - gap * (across - 1.)) / across;
    let mut faces = faces.into_iter();
    column()
        .size(px(size))
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(gap))
        .rounded(px(size * 0.25))
        .bg(cx.paint().surface_container_high)
        .children(rows.iter().map(|count| {
            let faces = faces
                .by_ref()
                .take(*count)
                .map(|face| person(&face.id, face.name, face.picture, cell, cx).square());
            row().gap(px(gap)).children(faces.collect::<Vec<_>>())
        }))
        .into_any_element()
}
