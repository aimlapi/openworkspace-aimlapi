//! The paragraphs of a mail as the workspace counts them, so that a project can keep one and find its place again.
//! The workspace looks at the exact place in its own reading of the body, which is that of
//! modules/mail/contracts/anchors.ts: this follows it step by step.

use ows_ui::passage::{Passage, Resource};
use serde_json::{Value, json};

/// How much of a body is read, in units of UTF-16, which every place in it is counted in.
const LONGEST: usize = 200_000;
const MOST: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Paragraph {
    /// Which body it is in: the one laid out, or the plain one.
    pub part: &'static str,
    pub start: usize,
    pub text: String,
}
impl Paragraph {
    /// What a project is handed of it.
    pub fn passage(&self, workspace: &str, mailbox: &str, message: &str) -> Passage {
        let anchor = json!({
            "kind": "mailPart", "mailboxId": mailbox, "messageId": message, "mimePart": self.part,
            "startOffset": self.start, "quote": { "exact": self.text },
        });
        let Value::Object(anchor) = anchor else {
            unreachable!("it was just written as an object")
        };
        Passage {
            resource: Resource {
                kind: "mail.message".into(),
                id: json!([mailbox, message]).to_string(),
                workspace: workspace.into(),
            },
            anchor,
            ..Default::default()
        }
    }
}

/// The paragraphs of the body that was laid out, and those that only the plain one has.
pub fn paragraphs(text: &str, html: Option<&str>) -> Vec<Paragraph> {
    let laid = even(&words_of(html.unwrap_or_default()));
    let mut all = split(&laid, "text/html", false);
    let plain = even(text);
    let blank = has_blank_line(&plain);
    let mut others = split(&plain, "text/plain", blank);
    others.retain(|one| all.iter().all(|known| known.text != one.text));
    all.append(&mut others);
    all
}

fn bounded(text: &str) -> &str {
    let mut units = 0;
    let end = text.char_indices().find(|(_, letter)| {
        units += letter.len_utf16();
        units > LONGEST
    });
    end.map_or(text, |(end, _)| &text[..end])
}
/// With one kind of line end.
fn even(text: &str) -> String {
    bounded(text).replace("\r\n", "\n").replace('\r', "\n")
}
fn is_gap(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}
fn has_blank_line(text: &str) -> bool {
    let mut lines = text.split('\n');
    // What parts two paragraphs stands between line ends, as the first line and the last do not.
    lines.next();
    lines.next_back();
    lines.any(|line| line.bytes().all(is_gap))
}

fn split(text: &str, part: &'static str, at_blank_lines: bool) -> Vec<Paragraph> {
    let mut found = vec![];
    let mut units = 0;
    let mut start = 0;
    // Where a paragraph begins and how far it reaches, both in lines that follow each other.
    let mut open: Option<(usize, usize)> = None;
    let mut keep = |from: usize, to: usize| {
        let is_space = |letter: char| " \t\n\r\u{b}\u{c}\u{a0}".contains(letter);
        let piece = &text[from..to];
        let words = piece.trim_start_matches(is_space);
        let from = from + piece.len() - words.len();
        let words = words.trim_end_matches(is_space);
        if words.trim().is_empty() || found.len() == MOST {
            return;
        }
        units += text[start..from].encode_utf16().count();
        start = from;
        found.push(Paragraph {
            part,
            start: units,
            text: words.to_owned(),
        });
    };
    let mut at = 0;
    for line in text.split('\n') {
        let end = at + line.len();
        if !at_blank_lines {
            keep(at, end);
        } else if line.bytes().all(is_gap) {
            if let Some((from, to)) = open.take() {
                keep(from, to);
            }
        } else {
            open = Some((open.map_or(at, |(from, _)| from), end));
        }
        at = end + 1;
    }
    if let Some((from, to)) = open {
        keep(from, to);
    }
    found
}

/// The words of a page: what is no text falls away, and what stands on lines of its own gets them.
fn words_of(html: &str) -> String {
    let source = bounded(html);
    let bytes = source.as_bytes();
    let lower = source.to_ascii_lowercase();
    let mut out = String::new();
    let mut at = 0;
    while let Some(found) = source[at..].find('<') {
        let open = at + found;
        out.push_str(&source[at..open]);
        if source[open..].starts_with("<!--") {
            match source[open + 4..].find("-->") {
                Some(end) => at = open + 4 + end + 3,
                None => return tidy(&out),
            }
            continue;
        }
        let begins = |byte: &u8| byte.is_ascii_alphabetic() || b"/!?".contains(byte);
        if !bytes.get(open + 1).is_some_and(begins) {
            out.push('<');
            at = open + 1;
            continue;
        }
        let close = match tag_end(bytes, open) {
            End::Closed(close) => close,
            // Another tag begins inside: this one was only text.
            End::Broken(next) => {
                out.push_str(&source[open..next]);
                at = next;
                continue;
            }
            End::Missing => return tidy(&out),
        };
        let ends = bytes[open + 1] == b'/';
        let name = &lower[open + 1 + usize::from(ends)..close];
        let length = name
            .bytes()
            .position(|byte| !(byte.is_ascii_alphanumeric() || byte == b'-' || byte == b':'));
        let name = &name[..length.unwrap_or(name.len())];
        at = close + 1;
        if !ends && ["script", "style", "head", "title"].contains(&name) {
            let inside = source[open + 1 + name.len()..close].trim_end_matches([' ', '\t']);
            if inside.ends_with('/') {
                continue;
            }
            match past(&lower, name, at) {
                Some(end) => at = end,
                None => return tidy(&out),
            }
        } else if name == "br" || ends && STAND_ALONE.contains(&name) {
            out.push('\n');
        }
    }
    out.push_str(&source[at..]);
    tidy(&out)
}

const STAND_ALONE: [&str; 12] = [
    "p",
    "div",
    "li",
    "tr",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "table",
];

enum End {
    Closed(usize),
    Broken(usize),
    Missing,
}
fn tag_end(bytes: &[u8], open: usize) -> End {
    let mut quote = None;
    for (at, byte) in bytes.iter().enumerate().skip(open + 1) {
        match (quote, byte) {
            (Some(end), byte) if end == byte => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(byte),
            (None, b'>') => return End::Closed(at),
            (None, b'<') => return End::Broken(at),
            _ => {}
        }
    }
    End::Missing
}
/// Where what follows the end of `name` begins.
fn past(lower: &str, name: &str, mut at: usize) -> Option<usize> {
    let end = format!("</{name}");
    loop {
        at += lower[at..].find(&end)? + end.len();
        let rest = lower[at..].trim_start_matches([' ', '\t', '\r', '\n']);
        if rest.starts_with('>') {
            return Some(lower.len() - rest.len() + 1);
        }
    }
}

/// With its signs read, no gaps at the ends of lines and at most one empty line in a row.
fn tidy(text: &str) -> String {
    let (mut out, mut gap, mut lines) = (String::new(), String::new(), 0);
    for letter in decoded(text).chars() {
        match letter {
            '\r' => {}
            ' ' | '\t' => gap.push(letter),
            '\n' => {
                gap.clear();
                if lines < 2 {
                    out.push('\n');
                    lines += 1;
                }
            }
            _ => {
                out.push_str(&gap);
                gap.clear();
                lines = 0;
                out.push(letter);
            }
        }
    }
    let is_space = |letter: char| letter.is_whitespace() || letter == '\u{feff}';
    out.trim_matches(is_space).to_owned()
}
fn decoded(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(14).position(|byte| byte == b';');
        let sign = end.and_then(|end| Some((sign(&rest[1..end])?, end + 1)));
        let (letter, length) = sign.unwrap_or(('&', 1));
        out.push(letter);
        rest = &rest[length..];
    }
    out + rest
}
fn sign(name: &str) -> Option<char> {
    let name = name.to_ascii_lowercase();
    let code = |digits: &str, radix: u32, most: usize| {
        let fits = (1..=most).contains(&digits.len());
        let code = digits
            .bytes()
            .all(|byte| char::from(byte).is_digit(radix))
            .then(|| u32::from_str_radix(digits, radix));
        let code = code.filter(|_| fits)?.ok()?;
        char::from_u32(code).filter(|_| code > 0)
    };
    if let Some(digits) = name.strip_prefix("#x") {
        return code(digits, 16, 6);
    }
    if let Some(digits) = name.strip_prefix('#') {
        return code(digits, 10, 7);
    }
    Some(match name.as_str() {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_so_much() {
        let long = "\u{1f3d7} word\n".repeat(MOST + 1);
        assert_eq!(paragraphs(&long, None).len(), MOST);
        let html = format!("<p>{}</p><p>beyond</p>", "\u{1f3d7}".repeat(LONGEST));
        let found = paragraphs("", Some(&html));
        assert_eq!(found.len(), 1);
        // The tag before it is read as well, and no sign is cut in two.
        assert_eq!(found[0].text.encode_utf16().count(), LONGEST - 4);
    }

    /// What the page makes of the same mails.
    #[test]
    fn counts_as_the_page_does() {
        let mails: Vec<Value> =
            serde_json::from_str(include_str!("paragraphs.json")).expect("a list of mails");
        assert!(mails.len() > 10);
        for mail in mails {
            let text = mail["text"].as_str().unwrap_or_default();
            let found = paragraphs(text, mail["html"].as_str());
            let found = found
                .iter()
                .map(|one| json!([one.part, one.start, one.text]));
            assert_eq!(Value::Array(found.collect()), mail["paragraphs"], "{mail}");
        }
    }
}
