//! What a person needs of a page and of a letter, tried on the engine that is there.

mod server;

use gpui::{
    AnyWindowHandle, App, AppContext, AsyncApp, Bounds, Context, Entity, IntoElement,
    ParentElement, QuitMode, Render, Styled, WeakEntity, Window, WindowBounds, WindowOptions, div,
    point, px, size,
};
use gpui_component::{Root, WindowExt};
use ows_client::{Address, Api, Client, Store};
use ows_ui::{
    Language, Look, Named, Paints, Route, Workspace, assets::Assets, parts, speak, tour::Stands,
    when::Clock, workspace::Here,
};
#[cfg(target_os = "linux")]
use ows_web::testing::{ask_a_gone_window, end_for_gone_windows};
use ows_web::{
    Pictures, WebPage, WebText,
    testing::{ask_page, ask_text, asked, browsed, press_page, press_text},
};
use server::Server;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    fmt::Debug,
    path::PathBuf,
    process::{Command, exit},
    rc::Rc,
    sync::Mutex,
    time::{Duration, Instant},
};

const COOKIE: &str = "trial_session=of-nobody";
const MOST: Duration = Duration::from_secs(90);
/// How long one part may take. What has not come by then is said, and the trial goes on with the next.
const PATIENCE: Duration = Duration::from_secs(12);
/// What is waited for, for whoever reads why the trial did not end.
static WAITS: Mutex<String> = Mutex::new(String::new());

const LETTER: &str = "<h2 style='color:#0b57d0'>Autumn letter</h2><p id='said'>Forty people came.</p>\
    <p><a href='https://elsewhere.example/letter'>Read on</a></p>\
    <img src='x' onerror=\"document.getElementById('said').textContent = 'A script ran'\">\
    <script>document.getElementById('said').textContent = 'A script ran';</script>";

/// The client's window, with room for one page or letter.
struct Room {
    page: Option<Entity<WebPage>>,
    letter: Option<Entity<WebText>>,
}
impl Render for Room {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .p(px(48.))
            .bg(cx.paint().surface_container)
            .children(self.page.clone())
            .children(self.letter.clone())
            .named("room")
    }
}

pub fn main() {
    if std::env::var("OWS_WEB_TRIAL").is_ok_and(|wanted| wanted == "1") {
        println!("The engine is {:?}.", wry::webview_version());
    } else {
        println!("OWS_WEB_TRIAL is not 1: no window is opened.");
        return;
    }
    std::thread::spawn(|| {
        std::thread::sleep(MOST);
        eprintln!(
            "After {MOST:?} it still waits for: {}",
            WAITS.lock().unwrap()
        );
        exit(1);
    });
    // A view that leaves its window too late ends the trial, although the client would go on.
    #[cfg(target_os = "linux")]
    end_for_gone_windows(true);
    let server = Server::start();
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            speak(Language::English, cx);
            Look::parse("google:light").expect("a look").apply(cx);
            // The trial goes on after its window.
            cx.set_quit_mode(QuitMode::Explicit);
            cx.spawn(async move |cx| {
                let whole = everything(&server, cx).await;
                exit(i32::from(!whole));
            })
            .detach();
        });
}

/// The workspace at a port, as a person with a session has it.
fn workspace(port: u16) -> Api {
    let address = Address::parse(&format!("127.0.0.1:{port}")).expect("an address");
    Api::with_cookie(&Client::default(), address.unencrypted(), COOKIE, "en-US")
}

/// Goes through all of it, and answers whether every part held.
async fn everything(server: &Server, cx: &mut AsyncApp) -> bool {
    let opened = Rc::new(RefCell::new(vec![]));
    cx.update(|cx| {
        let here = Here {
            api: workspace(server.port),
            store: Store::in_memory(),
            me: Default::default(),
            clock: Clock::new(Language::English),
            modules: HashSet::new(),
            portraits: false,
        };
        let opened = opened.clone();
        let open = move |route: Route, _: &mut Window, _: &mut App| {
            opened.borrow_mut().push(route.to_string());
        };
        Workspace::begin(here, open, cx);
    });
    let trial = Trial::open(cx).await;

    let page = trial.page(server);
    trial
        .until("the page is shown", async || trial.stands("web-view").await)
        .await;
    let cookies = server.cookies();
    let what = "it was asked for with the session's cookie";
    let all = !cookies.is_empty() && cookies.iter().all(|sent| sent == COOKIE);
    trial.say(what, all, &cookies);
    trial
        .until("a message of the page reaches the client", async || {
            trial.update(|_, cx| page.read(cx).title().starts_with("cookie: "))
        })
        .await;
    let title = trial.update(|_, cx| page.read(cx).title().to_string());
    let what = "the page's script does not see the cookie";
    trial.say(what, title == "cookie: none", &title);
    trial
        .until("the page is given no notice to put up", async || {
            let notice = "document.getElementById('notice').textContent";
            trial.ask(&page, notice).await == "1 waits, and no card stands here."
        })
        .await;
    trial.picture("page").await;

    for who in ["page", "frame"] {
        trial
            .until(&format!("the {who} speaks for itself"), async || {
                server.spoke(who).is_some()
            })
            .await;
        println!("by: {}", server.spoke(who).unwrap_or_default());
    }
    // What was said has long arrived by then.
    trial.pass(1000).await;
    let title = trial.update(|_, cx| page.read(cx).title().to_string());
    let (what, places) = ("and is not heard", opened.borrow().clone());
    let unheard = title == "cookie: none" && places.is_empty();
    trial.say(what, unheard, &(title, places));
    trial.ask(&page, "document.title = 'Another'; ''").await;
    trial
        .until("the client's own script still is", async || {
            trial.update(|_, cx| page.read(cx).title() == "Another")
        })
        .await;
    let learned = trial.ask(&page, "learned() ? 'yes' : 'no'").await;
    let what = "without the page learning how it speaks";
    trial.say(what, learned == "no", &learned);

    trial.ask(&page, "location.hash = '#/drive'; ''").await;
    trial
        .until(
            "another place of the workspace is the client's to open",
            async || opened.borrow().iter().any(|route| route.contains("drive")),
        )
        .await;
    // The page did that as it began.
    let unasked = browsed();
    let what = "a window that nobody asked for stays closed";
    trial.say(what, unasked.is_empty(), &unasked);
    let click = "document.getElementById('out').click(); ''";
    trial.ask(&page, click).await;
    trial.goes_to_the_browser("link").await;
    let said = trial.ask(&page, &middle_of("#window")).await;
    match place(&said) {
        Some((x, y)) => trial.update(|_, cx| press_page(page.read(cx), x, y)),
        None => trial.say("the link for a window is somewhere", false, &said),
    }
    trial.goes_to_the_browser("window").await;
    let stays = trial
        .ask(&page, "document.querySelector('h1').textContent")
        .await;
    trial.say("and the page stays", stays == "A page of the trial", &stays);

    trial.update(|window, cx| {
        let lead = "The page makes room for it.";
        parts::confirm(
            "A dialog of the client",
            lead,
            "Close",
            false,
            |_, _| {},
            window,
            cx,
        );
    });
    trial
        .until("the page is hidden for a dialog", async || {
            !trial.stands("web-view").await
                && trial.ask(&page, "document.visibilityState").await == "hidden"
        })
        .await;
    trial.picture("dialog").await;
    trial.update(|window, cx| window.close_dialog(cx));
    trial
        .until("the page is back after the dialog", async || {
            trial.stands("web-view").await
                && trial.ask(&page, "document.visibilityState").await == "visible"
        })
        .await;
    drop(page);

    // Nobody listens at a port that was just given back.
    let nowhere = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = nowhere.local_addr().expect("the port").port();
    drop(nowhere);
    trial.update(|_, cx| cx.global_mut::<Workspace>().api = workspace(port));
    let missing = trial.page(server);
    trial
        .until("a page that is missing says so", async || {
            trial.stands("web-problem").await
        })
        .await;
    trial.picture("missing").await;
    trial.update(|_, cx| cx.global_mut::<Workspace>().api = workspace(server.port));
    drop(missing);

    trial.letter().await;

    // One page is taken away while the window stays, and one goes with its window.
    let last = trial.page(server);
    trial
        .until("another page is shown", async || {
            trial.stands("web-view").await
        })
        .await;
    drop(last);
    trial.update(|_, cx| trial.put(None, None, cx));
    trial.pass(500).await;
    trial.say("the page is taken away", true, &());
    let last = trial.page(server);
    trial
        .until("one more page is shown", async || {
            trial.stands("web-view").await
        })
        .await;
    drop(last);
    trial.update(|window, _| window.remove_window());
    trial.pass(1000).await;
    trial.say("the window is closed with a page in it", true, &());

    let two = [trial.another().await, trial.another().await];
    for one in &two {
        let page = one.page(server);
        let what = "a page is shown in a window of its own";
        one.until(what, async || {
            one.update(|_, cx| page.read(cx).title() == "cookie: none")
        })
        .await;
    }
    for one in &two {
        one.update(|window, _| window.remove_window());
    }
    trial.pass(1000).await;
    trial.say("both windows are closed right after one another", true, &());

    server.hold();
    let one = trial.another().await;
    one.page(server);
    one.until("a page is asked for and does not come", async || {
        server.held() > 0
    })
    .await;
    one.update(|window, _| window.remove_window());
    trial.pass(1000).await;
    trial.say("its window is closed while it loads", true, &());
    let one = trial.another().await;
    one.page(server);
    one.update(|window, _| window.remove_window());
    trial.pass(1000).await;
    trial.say("another is closed before its page has begun", true, &());

    #[cfg(target_os = "linux")]
    {
        end_for_gone_windows(false);
        let noted = ask_a_gone_window();
        const CONFIGURE_WINDOW: u8 = 12;
        let what = "what comes too late for a window is noted, and ends nothing";
        trial.say(what, noted.contains(&CONFIGURE_WINDOW), &noted);
    }
    !trial.failed.get()
}

/// The script that says where the middle of a part of the page is, for `place`.
fn middle_of(part: &str) -> String {
    format!(
        "(({{ x, y, width, height }}) => `${{x + width / 2}} ${{y + height / 2}}`)\
         (document.querySelector('{part}').getBoundingClientRect())"
    )
}
fn place(said: &str) -> Option<(f64, f64)> {
    let (x, y) = said.split_once(' ')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

struct Trial {
    cx: AsyncApp,
    window: AnyWindowHandle,
    /// The window alone keeps what is in it, so that it goes with the window.
    room: WeakEntity<Room>,
    /// Whether a part did not hold, in any window.
    failed: Rc<Cell<bool>>,
}

impl Trial {
    async fn open(cx: &mut AsyncApp) -> Self {
        let bounds = Bounds::new(point(px(40.), px(40.)), size(px(900.), px(640.)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let room = cx.new(|_| Room {
            page: None,
            letter: None,
        });
        let kept = room.downgrade();
        let window = cx
            .open_window(options, |window, cx| {
                cx.new(|cx| Root::new(room, window, cx))
            })
            .await
            .expect("a window")
            .into();
        Self {
            cx: cx.clone(),
            window,
            room: kept,
            failed: Rc::default(),
        }
    }
    /// The same in one more window.
    async fn another(&self) -> Self {
        Self {
            failed: self.failed.clone(),
            ..Self::open(&mut self.cx.clone()).await
        }
    }
    fn update<R>(&self, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.window
            .update(&mut self.cx.clone(), |_, window, cx| act(window, cx))
            .expect("the window is open")
    }
    async fn pass(&self, millis: u64) {
        let time = Duration::from_millis(millis);
        self.cx.background_executor().timer(time).await;
    }
    /// Puts something else in the room.
    fn put(&self, page: Option<Entity<WebPage>>, letter: Option<Entity<WebText>>, cx: &mut App) {
        let changed = self.room.update(cx, |room, cx| {
            (room.page, room.letter) = (page, letter);
            cx.notify();
        });
        changed.expect("the window is open");
    }
    /// A new page in the room, in the place of what was there.
    fn page(&self, server: &Server) -> Entity<WebPage> {
        self.update(|window, cx| {
            let route = Route::of(["file", "trial"]);
            let frames = vec![format!("http://127.0.0.1:{}", server.frames)];
            let page = cx.new(|cx| WebPage::framing(&["file"], route, frames, window, cx));
            self.put(Some(page.clone()), None, cx);
            page
        })
    }

    async fn until(&self, what: &str, mut done: impl AsyncFnMut() -> bool) {
        what.clone_into(&mut WAITS.lock().unwrap());
        let started = Instant::now();
        while !done().await {
            if started.elapsed() > PATIENCE {
                return self.say(what, false, &"nothing, for as long as a part may take");
            }
            self.pass(100).await;
        }
        self.say(what, true, &());
    }
    async fn goes_to_the_browser(&self, leads: &str) {
        let leads = format!("https://elsewhere.example/{leads}");
        let what = format!("{leads} goes to the browser");
        self.until(&what, async || browsed().contains(&leads)).await;
    }
    /// Says how a part went. Where it did not hold, also what was there, and where the views asked to go meanwhile.
    fn say(&self, what: &str, holds: bool, found: &dyn Debug) {
        let asked = asked();
        if holds {
            return println!("{what} ... ok");
        }
        self.failed.set(true);
        println!("{what} ... FAILED\n  It found {found:?}.\n  The views asked for {asked:#?}.");
    }
    /// Whether a part of the client is on the screen, once the window is drawn again.
    async fn stands(&self, name: &str) -> bool {
        Stands::begin_drawing();
        while Stands::place("room").is_none() {
            self.update(|window, _| window.refresh());
            self.pass(50).await;
        }
        Stands::place(name).is_some()
    }
    async fn ask(&self, page: &Entity<WebPage>, script: &str) -> String {
        let answer = self.update(|_, cx| ask_page(page.read(cx), script));
        match answer {
            Some(answer) => answer.await.ok().flatten().unwrap_or_default(),
            None => String::new(),
        }
    }

    /// Given text: its script does not run, it is as high as the client is told, and its link goes to the app.
    async fn letter(&self) {
        let followed = Rc::new(RefCell::new(vec![]));
        let letter = self.update(|window, cx| {
            let followed = followed.clone();
            let follow = move |address: &str, _: &mut Window, _: &mut App| {
                followed.borrow_mut().push(address.to_owned());
            };
            let letter = cx.new(|cx| WebText::new(LETTER, Pictures::Blocked, follow, window, cx));
            self.put(None, Some(letter.clone()), cx);
            letter
        });
        self.until("a letter is shown", async || self.stands("web-text").await)
            .await;
        self.until("it is as high as its text", async || {
            let high = self.update(|_, cx| letter.read(cx).height());
            high.is_some_and(|high| high > px(80.) && high < px(500.))
        })
        .await;
        self.picture("letter").await;
        let ask = async |script: &str| {
            let answer = self.update(|_, cx| ask_text(letter.read(cx), script));
            let answer = answer.expect("the letter has a view");
            answer.await.ok().flatten().unwrap_or_default()
        };
        let said = ask("document.getElementById('said').textContent").await;
        self.say(
            "its script does not run",
            said == "Forty people came.",
            &said,
        );
        let link = ask(&middle_of("a")).await;
        let Some((x, y)) = place(&link) else {
            return self.say("its link is somewhere", false, &link);
        };
        self.update(|_, cx| press_text(letter.read(cx), x, y));
        self.until("its link goes to the app", async || {
            followed.borrow().as_slice() == ["https://elsewhere.example/letter"]
        })
        .await;
    }

    /// The whole screen, as a person has it: what the web view draws is in no picture GPUI makes. Without a folder for
    /// it, or a system that takes one, there is none.
    async fn picture(&self, name: &str) {
        let Some(folder) = std::env::var_os("OWS_PICTURES").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&folder).expect("a folder for the pictures");
        self.pass(700).await;
        let system = std::env::consts::OS;
        let file = folder.join(format!("web-{system}-{name}.png"));
        let taken = self
            .cx
            .background_executor()
            .spawn(async move { taken(&file) })
            .await;
        println!("a picture of it: {taken:?}");
    }
}

#[cfg(target_os = "linux")]
fn taken(file: &std::path::Path) -> std::io::Result<std::process::ExitStatus> {
    Command::new("import")
        .args(["-window", "root"])
        .arg(file)
        .status()
        .or_else(|_| {
            Command::new("xwd")
                .args(["-root", "-silent", "-out"])
                .arg(file.with_extension("xwd"))
                .status()
        })
}
#[cfg(windows)]
fn taken(file: &std::path::Path) -> std::io::Result<std::process::ExitStatus> {
    const TAKE: &str = "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; \
        $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \
        $picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height; \
        $draws = [System.Drawing.Graphics]::FromImage($picture); \
        $draws.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size); \
        $picture.Save($env:OWS_PICTURE)";
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", TAKE])
        .env("OWS_PICTURE", file)
        .status()
}
