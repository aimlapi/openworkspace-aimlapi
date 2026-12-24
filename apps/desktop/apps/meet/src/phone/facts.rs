//! What the server says of the telephone (`modules/rtc/server/phone.ts`): which number the person has, which lines
//! they may use, the call there is and those there were. The server describes these answers only as objects, so their
//! shapes are written here.

use ows_calls::contract::IceServer;
use serde::Deserialize;

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Status {
    /// Whether the person has an extension.
    pub enabled: bool,
    /// Whether the service runs that leads to the telephones.
    pub ready: bool,
    pub number: String,
    /// Raised with each change an administrator makes: what was prepared before is worth nothing after it.
    pub revision: i64,
    pub lines: Vec<Line>,
    pub extensions: Vec<Extension>,
    pub call: Option<Call>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Line {
    pub id: String,
    pub name: String,
    pub number: String,
    /// It leads to a switchboard with short numbers of its own, and not into the public network.
    pub office: bool,
    /// The country numbers without a country's code are read in.
    pub region: String,
    pub prefixes: Vec<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Extension {
    pub user: String,
    pub number: String,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Call {
    pub id: String,
    pub incoming: bool,
    pub number: String,
    pub at: i64,
    /// The member at the other end, where it is one.
    pub peer: Option<String>,
    pub line: Option<String>,
    pub line_name: Option<String>,
    /// `ringing`, `connecting` or `connected`.
    pub state: String,
    pub answered: Option<i64>,
    pub codec: String,
    pub held: bool,
    /// Whether it is this person who holds it.
    pub mine: bool,
    /// The other end chose another format: this side has to describe itself again.
    pub retune: bool,
    /// Another device of the person has it.
    pub other: bool,
    pub ice: Vec<IceServer>,
    pub diagnostic: Option<Diagnostic>,
}
impl Call {
    pub fn rings(&self) -> bool {
        self.incoming && self.state == "ringing"
    }
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Diagnostic {
    pub status: Option<i64>,
    pub detail: Option<String>,
    pub media_error: bool,
}
/// A call that was.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Record {
    #[serde(flatten)]
    pub call: Call,
    pub ended: Option<i64>,
    #[serde(default)]
    pub result: String,
}
/// A number the server is ready to call, for a minute.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Preview {
    pub id: String,
    pub number: String,
    pub from: String,
    pub line: Option<String>,
    pub codec: String,
    pub ice: Vec<IceServer>,
}

impl Status {
    pub fn line(&self, id: &str) -> Option<&Line> {
        self.lines.iter().find(|line| line.id == id)
    }
    /// Whose extension a number is.
    pub fn extension(&self, number: &str) -> Option<&Extension> {
        self.extensions.iter().find(|one| one.number == number)
    }
    /// The first line that leads to a number, where it is nobody's extension.
    pub fn way(&self, digits: &str) -> Option<&Line> {
        self.lines.iter().find(|line| line.leads_to(digits))
    }
    /// Whom the call could be given to.
    pub fn others<'a>(&'a self, call: &'a Call) -> impl Iterator<Item = &'a Extension> {
        self.extensions
            .iter()
            .filter(|one| one.number != self.number && Some(&one.user) != call.peer.as_ref())
    }
    /// Whether a call that was can be made again: its line is still there, or the member still has the number.
    pub fn can_repeat(&self, call: &Call) -> bool {
        match (&call.line, &call.peer) {
            (Some(line), _) => self.line(line).is_some(),
            (None, Some(peer)) => {
                let known = self.extension(&call.number);
                known.is_some_and(|known| &known.user == peer)
            }
            (None, None) => false,
        }
    }
}
impl Line {
    fn leads_to(&self, digits: &str) -> bool {
        let number = self.dialed(digits);
        let fits = if self.office {
            number.len() <= 8
        } else {
            number.starts_with('+')
        };
        fits && self
            .prefixes
            .iter()
            .any(|prefix| number.starts_with(prefix))
    }
    /// The number as this line dials it.
    pub fn dialed(&self, digits: &str) -> String {
        if self.office {
            digits.to_owned()
        } else {
            public_number(digits, &self.region)
        }
    }
}

/// A number without the signs people write between its digits.
pub fn clean(value: &str) -> String {
    let signs = |letter: &char| !"() .-".contains(*letter);
    value.trim().chars().filter(signs).collect()
}
/// Whether something typed is a number or the beginning of one, and not a name.
pub fn is_number(value: &str) -> bool {
    let digits = value.strip_prefix('+').unwrap_or(value);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}
/// What the field for a number takes: up to twenty digits, `*` and `#`, after a plus or none.
pub fn may_stand(value: &str) -> bool {
    let digits = value.strip_prefix('+').unwrap_or(value);
    let known = |byte: u8| byte.is_ascii_digit() || byte == b'*' || byte == b'#';
    digits.len() <= 20 && digits.bytes().all(known)
}

/// A number with its country's code, where the way it is written says which one that is
/// (`publicNumber` in `platform/core/src/phone.ts`). A short one stays as it is: it may be an extension.
pub fn public_number(input: &str, region: &str) -> String {
    let digits = clean(input);
    if digits.starts_with('+') || !is_number(&digits) {
        return digits;
    }
    let bytes = digits.as_bytes();
    let from = |at: usize, first: u8| (first..=b'9').contains(&bytes[at]);
    let long = digits.len();
    if digits.starts_with("00") && (9..=17).contains(&long) && from(2, b'1') {
        format!("+{}", &digits[2..])
    } else if region == "US" && long == 10 && from(0, b'2') && from(3, b'2') {
        format!("+1{digits}")
    } else if region == "CN" && long == 11 && bytes[0] == b'1' && from(1, b'3') {
        format!("+86{digits}")
    } else if (9..=15).contains(&long) && from(0, b'1') {
        format!("+{digits}")
    } else {
        digits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_the_server_reads_them() {
        let same = [
            ("+1 (202) 555-0144", "", "+12025550144"),
            ("0044 20 7946 0000", "", "+442079460000"),
            ("202 555 0144", "US", "+12025550144"),
            ("202 155 0144", "US", "+2021550144"),
            ("138 0013 8000", "CN", "+8613800138000"),
            ("138 0013 8000", "", "+13800138000"),
            // An extension stays one.
            ("1002", "US", "1002"),
            ("02079460000", "", "02079460000"),
        ];
        for (typed, region, number) in same {
            assert_eq!(public_number(typed, region), number, "{typed} in {region}");
        }
    }

    #[test]
    fn a_line_is_found_for_a_number() {
        let line = |id: &str, office, prefixes: &[&str]| Line {
            id: id.into(),
            office,
            region: "US".into(),
            prefixes: prefixes.iter().map(|it| it.to_string()).collect(),
            ..Line::default()
        };
        let status = Status {
            lines: vec![line("office", true, &["2"]), line("public", false, &["+1"])],
            ..Status::default()
        };
        let way = |digits: &str| status.way(digits).map(|line| line.id.as_str());
        assert_eq!(way("204"), Some("office"));
        assert_eq!(way("2025550144"), Some("public"));
        assert_eq!(way("+442079460000"), None);
        assert_eq!(way("304"), None);
    }

    #[test]
    fn a_call_is_repeated_where_it_still_leads_to_the_same() {
        let status: Status = serde_json::from_value(serde_json::json!({
            "enabled": true, "number": "1001",
            "lines": [{ "id": "one", "prefixes": ["+1"] }],
            "extensions": [{ "user": "grace", "number": "1002" }, { "user": "ada", "number": "1001" }],
        }))
        .unwrap();
        let call = |line: Option<&str>, peer: Option<&str>| Call {
            number: "1002".into(),
            line: line.map(Into::into),
            peer: peer.map(Into::into),
            ..Call::default()
        };
        assert!(status.can_repeat(&call(Some("one"), None)));
        assert!(!status.can_repeat(&call(Some("gone"), None)));
        assert!(status.can_repeat(&call(None, Some("grace"))));
        assert!(!status.can_repeat(&call(None, Some("hedy"))));
        assert!(!status.can_repeat(&call(None, None)));
        assert_eq!(status.others(&call(None, None)).count(), 1);
        assert_eq!(status.others(&call(None, Some("grace"))).count(), 0);
    }

    #[test]
    fn a_name_is_no_number() {
        assert!(is_number("+4420") && is_number("1002"));
        assert!(!is_number("") && !is_number("+") && !is_number("Ada") && !is_number("*31"));
        assert!(may_stand("") && may_stand("+") && may_stand("*31#"));
        assert!(!may_stand("1+2") && !may_stand("Ada") && !may_stand(&"1".repeat(21)));
    }
}
