//! Faces: a person's picture or portrait, and an agent's face. They are the page's, picture for picture, so that
//! everyone looks the same everywhere (`platform/core/src/member-portraits.ts` and `agent-face.ts`).

use crate::{
    News, Workspace,
    parts::{Avatar, avatar},
    work::aside,
    workspace::Hub,
};
use gpui::{App, Entity, SharedString, WeakEntity};
use ows_api::organization::{MemberList, MemberListInput, member_list::Member};
use ows_client::{Api, CallError, api::Answer};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    time::Duration,
};

const PORTRAITS: [u32; 54] = [
    2, 62, 3, 7, 44, 8, 10, 21, 1, 17, 94, 60, 25, 97, 43, 24, 46, 85, 9, 28, 95, 90, 59, 86, 101,
    102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120,
    121, 122, 123, 124, 125, 126, 127, 128, 129, 130,
];

/// Someone, as the workspace shows them: their picture, else the portrait their id leads to, else a letter. Where what
/// names them brings no picture, the person at the computer has the one of their account, and a member the one they
/// have in the directory, once it is known.
pub fn person(
    id: &str,
    name: impl Into<SharedString>,
    picture: Option<String>,
    size: f32,
    cx: &App,
) -> Avatar {
    let workspace = Workspace::try_of(cx);
    let portraits = workspace.is_some_and(|workspace| workspace.portraits);
    let chosen = || {
        let me = &workspace?.me.user;
        if me.id == id {
            return me.picture.clone();
        }
        let (picture, asks) = pictures(cx, |pictures| (pictures.of(id), pictures.begins()));
        if asks {
            ask(cx);
        }
        picture
    };
    let picture = picture
        .filter(|path| !path.is_empty())
        .or_else(chosen)
        .or_else(|| (portraits && !id.is_empty()).then(|| portrait(id)));
    avatar(name, picture, size)
}

fn portrait(id: &str) -> String {
    let hash = id.chars().fold(7u32, |hash, letter| {
        hash.wrapping_mul(31).wrapping_add(letter as u32)
    });
    let number = PORTRAITS[hash as usize % PORTRAITS.len()];
    let set = if number < 101 { "avatarly" } else { "fluent" };
    format!("/avatars/{set}/{number}.webp")
}

/// How many the directory is asked for in one call. It takes no more.
const TOGETHER: usize = 200;
/// Those who are drawn within this time are asked for together.
const MOMENT: Duration = Duration::from_millis(20);

/// The pictures of the members, for whatever names somebody and brings none. Everybody is asked for once as long as
/// the workspace is open, whatever came of it: who is no member, such as an agent or a contact, is just not known.
#[derive(Default)]
struct Pictures {
    known: HashMap<String, String>,
    asked: HashSet<String>,
    wanted: Vec<String>,
    /// Whether somebody asks already. They take along who is wanted meanwhile.
    asking: bool,
    /// The person may not read the directory, as a guest. That is not tried again for every name.
    refused: bool,
    /// Whether it is heard when somebody has another picture.
    hears: bool,
}

impl Pictures {
    /// Somebody's picture. Who was not asked for yet is wanted from here on.
    fn of(&mut self, id: &str) -> Option<String> {
        if !self.refused && !id.is_empty() && !self.asked.contains(id) {
            self.asked.insert(id.to_owned());
            self.wanted.push(id.to_owned());
        }
        self.known.get(id).cloned()
    }
    /// Whether whoever wants to know has to ask, because nobody does yet.
    fn begins(&mut self) -> bool {
        let begins = !self.asking && !self.wanted.is_empty();
        self.asking |= begins;
        begins
    }
    /// Those to ask for now. With the last of them the asking ends.
    fn next(&mut self) -> Option<Vec<String>> {
        let some = self.wanted.len().min(TOGETHER);
        self.asking = some > 0;
        self.asking.then(|| self.wanted.drain(..some).collect())
    }
    /// Keeps what the directory answered, and says whether anybody looks different now. Without an answer everybody
    /// keeps the picture they had.
    fn take(&mut self, ids: &[String], answer: Answer<Vec<Member>>, portraits: bool) -> bool {
        let members = match answer {
            Ok(members) => members,
            Err(error) => {
                if matches!(error, CallError::Refused(_)) {
                    self.refused = true;
                    self.wanted.clear();
                }
                return false;
            }
        };
        let pictures = members.into_iter().filter_map(|member| {
            let picture = member.picture.filter(|path| !path.is_empty())?;
            Some((member.user_id, picture))
        });
        let mut pictures: HashMap<_, _> = pictures.collect();
        let mut differs = false;
        for id in ids {
            let now = pictures.remove(id);
            let before = match &now {
                Some(now) => self.known.insert(id.clone(), now.clone()),
                None => self.known.remove(id),
            };
            differs |= before != now && {
                let shown =
                    |picture: Option<String>| picture.or_else(|| portraits.then(|| portrait(id)));
                shown(before) != shown(now)
            };
        }
        differs
    }
    /// Wants to know again who has which picture: one of those who were asked for, or all. Until the answer they keep
    /// the one they had.
    fn forget(&mut self, id: Option<&str>) {
        match id {
            Some(id) => {
                if self.asked.contains(id) && !self.wanted.iter().any(|wanted| wanted == id) {
                    self.wanted.push(id.to_owned());
                }
            }
            None => {
                self.refused = false;
                self.wanted = self.asked.iter().cloned().collect();
            }
        }
    }
}

thread_local! {
    /// The pictures, and the workspace they are from. Faces are drawn without the right to change anything of the
    /// application, so that they stand here and not in it.
    static PICTURES: RefCell<(Option<WeakEntity<Hub>>, Pictures)> = RefCell::default();
}

/// The pictures of the workspace that is open. What is known of another one is dropped.
fn pictures<R>(cx: &App, with: impl FnOnce(&mut Pictures) -> R) -> R {
    let hub = Workspace::hub(cx);
    PICTURES.with_borrow_mut(|(of, pictures)| {
        let same = of.as_ref().and_then(WeakEntity::upgrade);
        if same.as_ref() != Some(&hub) {
            (*of, *pictures) = (Some(hub.downgrade()), Pictures::default());
        }
        with(pictures)
    })
}

/// Asks the directory for whoever is wanted, one call after the other, and draws the windows again where somebody
/// looks different.
fn ask(cx: &App) {
    let hub = Workspace::hub(cx).downgrade();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(MOMENT).await;
        while let Some((api, ids)) = cx.update(|cx| next(&hub, cx)) {
            let input = MemberListInput {
                ids: Some(ids.clone()),
                ..Default::default()
            };
            let answer = aside(move || api.call::<MemberList>(&input)).await;
            let answer = answer.unwrap_or(Err(CallError::Offline));
            cx.update(|cx| {
                if !is_open(&hub, cx) {
                    return;
                }
                let portraits = Workspace::of(cx).portraits;
                if pictures(cx, |pictures| pictures.take(&ids, answer, portraits)) {
                    cx.refresh_windows();
                }
            });
        }
    })
    .detach();
}

/// Whether this is the workspace that is open still.
fn is_open(hub: &WeakEntity<Hub>, cx: &App) -> bool {
    Workspace::try_of(cx).is_some() && *hub == Workspace::hub(cx)
}

fn next(hub: &WeakEntity<Hub>, cx: &mut App) -> Option<(Api, Vec<String>)> {
    if !is_open(hub, cx) {
        return None;
    }
    if !pictures(cx, |pictures| std::mem::replace(&mut pictures.hears, true)) {
        cx.subscribe(&Workspace::hub(cx), heard).detach();
    }
    let ids = pictures(cx, Pictures::next)?;
    Some((Workspace::of(cx).api.clone(), ids))
}

/// Somebody took another picture, came or left, or that may have been missed.
fn heard(hub: Entity<Hub>, news: &News, cx: &mut App) {
    if !is_open(&hub.downgrade(), cx) {
        return;
    }
    let who = match news {
        News::Event(event) if event.kind.starts_with("organization.member.") => {
            event.data["userId"].as_str()
        }
        News::Event(event) if event.kind == "identity.account.profile.changed" => {
            event.data["account"].as_str()
        }
        // The first connection tells it too, when nothing can have been missed.
        News::Reread if hub.read(cx).returns > 0 => None,
        _ => return,
    };
    if who.is_none() && matches!(news, News::Event(_)) {
        return;
    }
    let begins = pictures(cx, |pictures| {
        pictures.forget(who);
        pictures.begins()
    });
    if begins {
        ask(cx);
    }
}

const SHAPES: [&str; 23] = [
    "controller",
    "barbell",
    "mug",
    "lightbulb",
    "chat-bubble",
    "sprout",
    "watering-can",
    "book",
    "brain",
    "bull",
    "bunny",
    "camera",
    "cat",
    "cloud",
    "egg",
    "ghost",
    "magnifier",
    "paint-brush",
    "palette",
    "rocket",
    "shield",
    "star",
    "witch-hat",
];
const COLORS: [&str; 9] = [
    "a8693f", "f2384b", "ff6a1a", "f8a01c", "1fbf68", "14b3a5", "1f7cf2", "8b5cf6", "ec4899",
];

/// What an agent looks like: a shape, and two colors as `#rrggbb`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub shape: String,
    pub color: String,
    pub eyes: String,
}

/// An agent, by its own face or the first one its id leads to. `state` is what it does: `idle`, `thinking`,
/// `working`, `waiting`, `blocked` or `done`.
pub fn agent(
    id: &str,
    name: impl Into<SharedString>,
    face: Option<Face>,
    state: &str,
    size: f32,
) -> Avatar {
    let face = face.unwrap_or_else(|| first_face(id));
    let plain = |color: &str| color.trim_start_matches('#').to_ascii_lowercase();
    let path = format!(
        "/workspace-api/agent-faces/v1/{}/{}/{}/{state}.png",
        face.shape,
        plain(&face.color),
        plain(&face.eyes)
    );
    avatar(name, Some(path), size)
}

/// The face an id leads to: FNV-1a over its UTF-16, as the server picks it.
pub fn first_face(id: &str) -> Face {
    let hash = id.encode_utf16().fold(0x811c_9dc5u32, |hash, unit| {
        (hash ^ u32::from(unit)).wrapping_mul(0x0100_0193)
    }) as usize;
    Face {
        shape: SHAPES[hash % SHAPES.len()].into(),
        color: COLORS[hash / SHAPES.len() % COLORS.len()].into(),
        eyes: "202124".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page's functions gave these: `memberPicture` and `firstFace`.
    #[test]
    fn faces_are_the_pages() {
        assert_eq!(portrait("local-user"), PORTRAIT);
        let face = first_face("agent-1");
        assert_eq!((face.shape.as_str(), face.color.as_str()), FACE);
    }

    fn ids(of: std::ops::Range<usize>) -> Vec<String> {
        of.map(|at| at.to_string()).collect()
    }
    fn member(id: &str, picture: Option<&str>) -> Member {
        Member {
            user_id: id.into(),
            picture: picture.map(Into::into),
            ..Default::default()
        }
    }

    #[test]
    fn everybody_is_asked_for_once() {
        let mut pictures = Pictures::default();
        assert!(!pictures.begins(), "nobody is wanted yet");
        for id in ["ada", "agent", "ada", ""] {
            assert_eq!(pictures.of(id), None);
        }
        assert!(pictures.begins());
        assert!(!pictures.begins(), "somebody asks already");
        let first = pictures.next().unwrap();
        assert_eq!(first, ["ada", "agent"]);
        // Who is drawn first while the answer is awaited comes with the next call.
        pictures.of("grace");
        assert!(!pictures.begins());
        assert!(pictures.take(&first, Ok(vec![member("ada", Some("/a.webp"))]), true));
        assert_eq!(pictures.of("ada").as_deref(), Some("/a.webp"));
        assert_eq!(pictures.of("agent"), None);
        assert_eq!(pictures.next().unwrap(), ["grace"]);
        assert_eq!(pictures.next(), None);
        assert!(!pictures.begins(), "the agent is not asked for again");
    }

    #[test]
    fn the_directory_is_asked_for_no_more_than_it_takes() {
        let mut pictures = Pictures::default();
        for id in ids(0..TOGETHER + 1) {
            pictures.of(&id);
        }
        assert_eq!(pictures.next().unwrap(), ids(0..TOGETHER));
        assert_eq!(pictures.next().unwrap(), ids(TOGETHER..TOGETHER + 1));
        assert_eq!(pictures.next(), None);
    }

    #[test]
    fn a_failure_is_not_tried_again() {
        let mut pictures = Pictures::default();
        pictures.of("ada");
        let asked = pictures.next().unwrap();
        assert!(!pictures.take(&asked, Err(CallError::Offline), true));
        assert_eq!(pictures.next(), None);
        pictures.of("ada");
        assert!(!pictures.begins());
        // Who may not read the directory asks for nobody else either.
        pictures.of("grace");
        pictures.of("alan");
        let refused = CallError::Refused(Default::default());
        assert!(!pictures.take(&["grace".into()], Err(refused), true));
        pictures.of("joan");
        assert!(!pictures.begins());
        // After the connection was gone that may be different, for them and for those before.
        pictures.forget(None);
        pictures.of("joan");
        assert!(pictures.begins());
        let mut again = pictures.next().unwrap();
        again.sort();
        assert_eq!(again, ["ada", "alan", "grace", "joan"]);
    }

    #[test]
    fn a_new_picture_replaces_the_one_before() {
        let mut pictures = Pictures::default();
        pictures.of("ada");
        let asked = pictures.next().unwrap();
        pictures.take(&asked, Ok(vec![member("ada", Some("/a.webp"))]), true);
        assert_eq!(pictures.next(), None);
        pictures.forget(Some("grace"));
        assert!(!pictures.begins(), "nobody drew them");
        pictures.forget(Some("ada"));
        pictures.forget(Some("ada"));
        assert_eq!(
            pictures.of("ada").as_deref(),
            Some("/a.webp"),
            "until the answer"
        );
        assert!(pictures.begins());
        assert_eq!(pictures.next().unwrap(), ["ada"]);
        assert!(pictures.take(&asked, Ok(vec![member("ada", Some("/b.webp"))]), true));
        assert_eq!(pictures.of("ada").as_deref(), Some("/b.webp"));
        assert!(pictures.take(&asked, Ok(vec![]), true), "they left");
        assert_eq!(pictures.of("ada"), None);
    }

    /// Nothing is drawn again for a picture that is the portrait which was shown.
    #[test]
    fn only_another_face_is_a_difference() {
        let mut pictures = Pictures::default();
        let asked = ["local-user".to_owned()];
        let same = || Ok(vec![member("local-user", Some(PORTRAIT))]);
        assert!(!pictures.take(&asked, same(), true));
        assert!(!pictures.take(&asked, Ok(vec![member("local-user", None)]), true));
        assert!(pictures.take(&asked, same(), false), "a letter was shown");
        assert!(!pictures.take(&asked, same(), false));
    }
    const PORTRAIT: &str = "/avatars/avatarly/25.webp";
    const FACE: (&str, &str) = ("paint-brush", "1fbf68");
}
