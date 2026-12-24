//! What a view is made with, and what it tells the client: how its page is getting on, and the few messages the
//! client's own script in the page sends. A message is checked by its word and its form here, and by where it came from
//! where it arrives.

use crate::lock::Lock;
use serde::Deserialize;
use std::path::PathBuf;

pub(crate) struct Plan {
    pub lock: Lock,
    /// The client's script. None for a view whose text runs none at all.
    pub script: Option<Script>,
    pub dark: bool,
}

/// The client's script for one view. A page's frames may reach the client as the page does, and not every engine says
/// which of them speaks. So the script is given a word of its own, and what comes without it is passed over.
pub(crate) struct Script {
    pub text: String,
    pub word: String,
}

/// How a page ended up not being shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    Offline,
    /// The page's process ended, for lack of memory or by a defect.
    Ended,
    Other(String),
}

/// Answers a question the view waits with.
pub(crate) type Reply<T> = Box<dyn FnOnce(T)>;

pub(crate) enum Told {
    /// The page draws.
    Shown,
    /// Everything the page asked for at first is there.
    Done,
    Failed(Fault),
    Said(Said),
    /// An address for the person's browser.
    Browser(String),
    /// The page wants another window for a place of the workspace.
    Window(String),
    /// The page saves a file. The reply says where it goes, or that it does not.
    Save {
        name: String,
        reply: Reply<Option<PathBuf>>,
    },
    Saved(PathBuf),
    NotSaved(String),
}

/// What the client's script in the page may say. Nothing in it is trusted to be more than words.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Said {
    /// The page's title.
    Title { value: String },
    /// The page is at another of its own places.
    Place { value: String },
    /// A place that is not the page's: the client opens it.
    Open { value: String },
    /// The color behind the page, as the style says it.
    Color { value: String },
    /// Something was typed or clicked in the page, so that it may have changes that are not saved.
    Touched,
}

/// The longest message that is read.
const MOST: usize = 8 * 1024;

impl Said {
    pub fn parse(message: &str, word: &str) -> Option<Self> {
        let message = message.strip_prefix(word)?;
        (message.len() <= MOST).then(|| serde_json::from_str(message).ok())?
    }
}

/// The `rgb(r, g, b)` and `rgba(r, g, b, a)` of a computed style.
pub(crate) fn color(text: &str) -> Option<gpui::Rgba> {
    let inside = text.split_once('(')?.1.strip_suffix(')')?;
    let mut parts = inside
        .split(',')
        .map(|part| part.trim().parse::<f32>().ok());
    let mut next = || parts.next().flatten().map(|part| part / 255.);
    Some(gpui::Rgba {
        r: next()?,
        g: next()?,
        b: next()?,
        a: 1.,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_messages_that_are_known_are_read() {
        assert_eq!(
            Said::parse(r##"word{"kind":"open","value":"#/chat/x"}"##, "word"),
            Some(Said::Open {
                value: "#/chat/x".into()
            })
        );
        assert_eq!(
            Said::parse(r#"word{"kind":"touched"}"#, "word"),
            Some(Said::Touched)
        );
        for message in [
            "",
            "open",
            r#"{"kind":"run","value":"rm"}"#,
            r#"{"kind":"open","value":7}"#,
            r#"{"kind":"open","value":"x","more":1}"#,
        ] {
            let message = format!("word{message}");
            assert_eq!(Said::parse(&message, "word"), None, "{message}");
        }
        for message in [
            r#"{"kind":"touched"}"#,
            r#"other{"kind":"touched"}"#,
            r#"{"kind":"touched"}word"#,
        ] {
            assert_eq!(Said::parse(message, "word"), None, "{message}");
        }
        let long = format!(r#"word{{"kind":"title","value":"{}"}}"#, "x".repeat(MOST));
        assert_eq!(Said::parse(&long, "word"), None);
    }

    #[test]
    fn a_style_says_its_color() {
        let read = color("rgb(248, 250, 253)").unwrap();
        assert!((read.r - 248. / 255.).abs() < 0.001 && read.a == 1.);
        assert_eq!(color("transparent"), None);
    }
}
