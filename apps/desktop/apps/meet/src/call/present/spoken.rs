//! A wish to present a file, as it is said to an agent: `lectureFileTitle` of `platform/core/src/call-presentation.ts`,
//! in the languages of the client. It only fills in what to look for: the person chooses the file.

/// The longest a wish and the longest a title can be.
const WISH: usize = 320;
const TITLE: usize = 256;

/// What is left of a text after a beginning, whatever its case.
fn after<'a>(text: &'a str, beginning: &str) -> Option<&'a str> {
    let head = text.get(..beginning.len())?;
    head.eq_ignore_ascii_case(beginning)
        .then(|| &text[beginning.len()..])
}
fn before<'a>(text: &'a str, end: &str) -> Option<&'a str> {
    let at = text.len().checked_sub(end.len())?;
    let tail = text.get(at..)?;
    tail.eq_ignore_ascii_case(end).then(|| &text[..at])
}
/// The same where the word may be left out.
fn perhaps<'a>(text: &'a str, words: &[&str]) -> &'a str {
    let mut left = words.iter().filter_map(|word| after(text, word));
    left.next().unwrap_or(text)
}

/// "present the plan", "open the plan and start the lecture", "start a lecture about the plan".
fn english(words: &str) -> Option<&str> {
    let words = perhaps(words, &["please "]).trim_start();
    let opened = after(words, "open ").or_else(|| after(words, "present "));
    let ends = |text| {
        let kinds = [
            ("lecture", ["start the ", "start an ", "start "]),
            ("presentation", ["give the ", "give a ", "give "]),
        ];
        kinds.into_iter().find_map(|(what, begins)| {
            let text = before(text, what)?;
            let text = before(text, "ai ").unwrap_or(text);
            let text = begins.iter().find_map(|begin| before(text, begin))?;
            before(text, " and ")
        })
    };
    if let Some(title) = opened.and_then(ends) {
        return Some(title);
    }
    if let Some(title) = after(words, "present ") {
        return Some(title);
    }
    let rest = perhaps(after(words, "start ")?, &["the ", "an "]);
    let rest = after(perhaps(rest, &["ai "]), "lecture ")?;
    ["on ", "from ", "with "]
        .iter()
        .find_map(|word| after(rest, word))
}

/// The same in Chinese: "open X and begin the lecture", "explain <<X>>".
fn chinese(words: &str) -> Option<&str> {
    let words = perhaps(words, &["\u{8bf7}"]);
    let words = perhaps(words, &["\u{5e2e}\u{6211}"]);
    let shown = ["\u{8bb2}\u{89e3}", "\u{6f14}\u{793a}"];
    if let Some(title) = shown.iter().find_map(|word| after(words, word)) {
        // Without the marks of a title it could be about anything.
        let title = title.trim();
        return (title.starts_with('\u{300a}') && title.ends_with('\u{300b}')).then_some(title);
    }
    let opened = ["\u{6253}\u{5f00}", "\u{9009}\u{62e9}"];
    let title = opened.iter().find_map(|word| after(words, word))?;
    let mut title = before(title, "\u{6f14}\u{8bb2}")?.trim_end();
    for words in [
        &["ai"][..],
        &["\u{5f00}\u{59cb}", "\u{8fdb}\u{884c}"],
        &["\u{5e76}", "\u{7136}\u{540e}"],
    ] {
        let mut left = words.iter().filter_map(|word| before(title, word));
        title = left.next().unwrap_or(title).trim_end();
    }
    Some(title.trim_end_matches([',', ' ', '\u{3001}', '\u{ff0c}']))
}

/// The file somebody asks an agent to give a lecture about.
pub fn title(said: &str) -> Option<String> {
    let words = said.trim();
    let words = words.trim_end_matches(['.', '!', '\u{3002}', '\u{ff01}']);
    let words = words.trim();
    let asks = words.ends_with(['?', '\u{ff1f}', '\u{61f}']);
    if words.is_empty() || asks || words.chars().count() > WISH {
        return None;
    }
    let title = english(words).or_else(|| chinese(words))?.trim();
    let title = title
        .strip_prefix(['"', '\u{201c}', '\u{300a}'])
        .unwrap_or(title);
    let title = title
        .strip_suffix(['"', '\u{201d}', '\u{300b}'])
        .unwrap_or(title)
        .trim();
    let fits = !title.is_empty() && title.chars().count() <= TITLE;
    fits.then(|| title.to_owned())
}

#[cfg(test)]
mod tests {
    use super::title;

    #[test]
    fn a_wish_names_the_file() {
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(title("present Q4 Brief"), some("Q4 Brief"));
        assert_eq!(
            title("please open Q4 Brief and start the lecture"),
            some("Q4 Brief")
        );
        assert_eq!(
            title("Present \u{201c}Q4 Brief\u{201d} and give a presentation."),
            some("Q4 Brief")
        );
        assert_eq!(title("Start an AI lecture on the plan"), some("the plan"));
        assert_eq!(
            title("present Sales and marketing"),
            some("Sales and marketing")
        );
        let plan = "\u{5b63}\u{5ea6}\u{89c4}\u{5212}";
        let open = |after: &str| title(&format!("\u{6253}\u{5f00}{after}"));
        let lecture = "\u{5f00}\u{59cb}\u{6f14}\u{8bb2}";
        assert_eq!(
            open(&format!("\u{300a}{plan}\u{300b}\u{5e76}{lecture}\u{3002}")),
            some(plan)
        );
        assert_eq!(open(&format!("{plan}\u{ff0c}{lecture}")), some(plan));
        assert_eq!(
            title(&format!(
                "\u{8bf7}\u{5e2e}\u{6211}\u{8bb2}\u{89e3}\u{300a}{plan}\u{300b}"
            )),
            some(plan)
        );
    }

    #[test]
    fn what_only_speaks_of_a_file_is_no_wish() {
        for said in [
            "",
            "start lecture",
            "present",
            "why did you present Q4 Brief?",
            "present Q4 Brief?",
            "we will present it later and see",
            "\u{8bb2}\u{89e3}\u{4e00}\u{4e0b}\u{8fd9}\u{4e2a}\u{95ee}\u{9898}",
            "\u{6253}\u{5f00}\u{5e76}\u{5f00}\u{59cb}\u{6f14}\u{8bb2}",
        ] {
            assert_eq!(title(said), None, "{said}");
        }
    }
}
