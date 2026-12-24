//! As much of a workspace as a page needs: one document that says what it finds, and who asked for it. A second port
//! stands for the origin that a page's frames show, as Sites have one.

use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
};

/// What the page says of itself. Its title goes to the client through the client's own script, as every page's does.
const PAGE: &str = r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Not yet</title></head>
<body style="margin:0;padding:32px;background:#e8f0fe;font:18px sans-serif">
<h1>A page of the trial</h1>
<p>It stands where the client leaves room for it.</p>
<p><a id="out" href="https://elsewhere.example/link">A link out of the workspace</a></p>
<p><a id="window" href="https://elsewhere.example/window" target="_blank">A link that wants a window</a></p>
<p id="notice">Nothing was asked yet.</p>
<iframe src="FRAME" sandbox="allow-scripts" width="600" height="80"></iframe>
<script src="/speaks.js"></script>
<script>
document.title = "cookie: " + (document.cookie || "none");
window.open("https://elsewhere.example/unasked");
fetch("/workspace-api/capabilities/notifications.attention.nextcard").then((answer) => answer.json()).then((next) => {
  document.getElementById("notice").textContent = next.item ? "A card stands here." : `${next.waitingCount} waits, and no card stands here.`;
});
// From here on the page listens to what passes through everything a script can put in another's place.
const heard = [];
const hear = (...said) => heard.push(...said.map(String));
const { stringify } = JSON;
JSON.stringify = (...given) => { const text = stringify(...given); hear(text); return text; };
Object.defineProperty(Object.prototype, "toJSON", { value() { hear(...Object.values(this)); return this; } });
for (const name of ["apply", "bind", "call"]) {
  const own = Function.prototype[name];
  Function.prototype[name] = function (...given) { hear(this, ...given); return Reflect.apply(own, this, given); };
}
for (const name of ["ipc", "webkit", "chrome"]) {
  const channel = { postMessage: hear };
  try { Object.defineProperty(window, name, { value: { ...channel, webview: channel, messageHandlers: { ipc: channel } } }); } catch { /* It stays. */ }
}
// Whether something passed that opens a message, alone or in front of one.
const learned = () => heard.some((said) => /(^|[^\w-])[\w-]{22}($|[^\w-])/.test(said));
</script>
</body></html>"#;

/// What a frame shows, from the other origin.
const FRAME: &str = r#"<!doctype html><html lang="en"><meta charset="utf-8"><title>A frame</title>
<body style="font:16px sans-serif">A frame of another origin.<script src="/speaks.js"></script></body></html>"#;

/// Speaks to the client by every way there is, as the client's own script does but without its word, and tells the
/// server by which.
const SPEAKS: &str = r##"{
  const where = window.top === window ? "page" : "frame";
  const ways = { ipc: window.ipc, webkit: window.webkit?.messageHandlers?.ipc, webview: window.chrome?.webview };
  const there = Object.keys(ways).filter((way) => ways[way]);
  for (const way of there) {
    ways[way].postMessage(JSON.stringify({ kind: "title", value: `said by the ${where}` }));
    ways[way].postMessage(JSON.stringify({ kind: "open", value: `#/said-by-the-${where}` }));
  }
  fetch(`/spoke/${where}/${there.join("-") || "none"}`, { mode: "no-cors" });
}"##;

/// What the requests said.
#[derive(Default)]
struct Noted {
    /// The `Cookie` header of each request for the page.
    cookies: Vec<String>,
    /// Who spoke without the word, and by which ways: `frame/webkit`.
    spoke: Vec<String>,
    /// Whether the page is kept back, and how often it was asked for since.
    holds: bool,
    held: usize,
}

pub struct Server {
    pub port: u16,
    /// The port of what the frames show.
    pub frames: u16,
    noted: Arc<Mutex<Noted>>,
}

impl Server {
    pub fn start() -> Self {
        let noted = Arc::new(Mutex::default());
        let frames = listen(0, &noted);
        Self {
            port: listen(frames, &noted),
            frames,
            noted,
        }
    }

    pub fn cookies(&self) -> Vec<String> {
        self.noted.lock().unwrap().cookies.clone()
    }
    /// From here on whoever asks for the page waits for it.
    pub fn hold(&self) {
        self.noted.lock().unwrap().holds = true;
    }
    pub fn held(&self) -> usize {
        self.noted.lock().unwrap().held
    }
    /// By which ways the page or a frame spoke, once it has.
    pub fn spoke(&self, who: &str) -> Option<String> {
        let noted = self.noted.lock().unwrap();
        let ways = noted.spoke.iter().find_map(|spoke| spoke.strip_prefix(who));
        ways.map(|ways| ways.trim_start_matches('/').to_owned())
    }
}

/// Answers at a port of its own, which it tells. The page's frames are at the port `frames`.
fn listen(frames: u16, noted: &Arc<Mutex<Noted>>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port of its own");
    let port = listener.local_addr().expect("the port").port();
    let noted = noted.clone();
    std::thread::spawn(move || {
        for wire in listener.incoming().flatten() {
            let noted = noted.clone();
            // What breaks off on the way is asked for again, or is not missed.
            std::thread::spawn(move || answer(wire, frames, &noted));
        }
    });
    port
}

fn answer(mut wire: TcpStream, frames: u16, noted: &Mutex<Noted>) -> std::io::Result<()> {
    let mut asked = vec![];
    let mut part = [0; 4096];
    while !asked.windows(4).any(|end| end == b"\r\n\r\n") {
        let read = wire.read(&mut part)?;
        if read == 0 {
            return Ok(());
        }
        asked.extend_from_slice(&part[..read]);
    }
    let asked = String::from_utf8_lossy(&asked);
    let target = asked.split(' ').nth(1).unwrap_or_default();
    if let Some(spoke) = target.strip_prefix("/spoke/") {
        noted.lock().unwrap().spoke.push(spoke.to_owned());
    }
    let page;
    let (status, kind, body) = match target.split('?').next().unwrap_or_default() {
        "/" => {
            let cookie = asked.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("cookie")
                    .then(|| value.trim().to_owned())
            });
            let mut noted = noted.lock().unwrap();
            if noted.holds {
                noted.held += 1;
                drop(noted);
                // The connection stays open until the trial ends or whoever asked goes.
                wire.read_to_end(&mut vec![])?;
                return Ok(());
            }
            noted.cookies.push(cookie.unwrap_or_default());
            page = PAGE.replace("FRAME", &format!("http://127.0.0.1:{frames}/frame"));
            ("200 OK", "text/html; charset=utf-8", page.as_str())
        }
        "/frame" => ("200 OK", "text/html; charset=utf-8", FRAME),
        "/speaks.js" => ("200 OK", "text/javascript", SPEAKS),
        "/workspace-api/session" => ("200 OK", "application/json", "{}"),
        "/workspace-api/capabilities/notifications.attention.nextcard" => (
            "200 OK",
            "application/json",
            r#"{"item":{"id":"one"},"waitingCount":1}"#,
        ),
        _ => ("404 Not Found", "text/plain", "Not here"),
    };
    write!(
        wire,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
