# Working in `apps/desktop/`

This applies together with the [repository guide](../../AGENTS.md). [README.md](README.md) says what the client is, [DESIGN.md](DESIGN.md) how it is built. This page says how an app of it is written. `apps/todos` is the example to read first: it is small and has a list, a detail, forms, menus, people, dates, a tour and texts.

## Where things are

| Crate | Holds |
| --- | --- |
| `api` (`ows-api`) | The types of the capabilities the client calls, made from the server's own description. Never written by hand |
| `client` (`ows-client`) | The address, the session, calls, the live channel, uploads and downloads, the store on the computer. No window |
| `ui` (`ows-ui`) | What every app is drawn with: colors, texts, times, faces, fields for people, parts, routes, the workspace as a global, the tour |
| `shell` (`ows-shell`) | The bar, the rail, search, notices, settings, and going from place to place |
| `web` (`ows-web`) | Pages of the workspace and given text in the system's web view. The only place that opens one |
| `computer` (`ows-computer`) | What the client does with the computer it runs on: starting with it, links and file types, updates, reports. No window |
| `sync` (`ows-sync`) | The sync folder without a window. `apps/sync` shows it |
| `sound` (`ows-sound`) | The microphone and the speaker for a voice message. Only `app` names it: everything else speaks to `ows_ui::voice` |
| `calls` (`ows-calls`), `engine` (`ows-engine`) | A call without a window, and the devices, formats and connections it runs on. `apps/meet` shows it |
| `apps/<name>` (`ows-<name>`) | One app each. It depends on `ows-ui` and `ows-api`, on `ows-client` for files, on `ows-web` for web content, and on no other app |
| `command` (`ows-command`) | The command line `ows`. Change `apps/cli` with it: its tests hold both |
| `app` (`ows-desktop`) | The program: the first run, the window, the list of apps |

What two apps need goes into `ui`. An app opens another only by a route: `open(Route::of(["file", id]), window, cx)`.

## An app

```rust
pub fn entry() -> Entry {
    ows_ui::texts::add(include_str!("../texts/en.json"), include_str!("../texts/zh-CN.json"));
    Entry { id: "tasks", name: "todos.name", module: "todos", routes: &["tasks"], pinned: false,
        page: page!(Todos) }
}
```

- `routes` are the first parts of the page's own addresses for the app, and `Page::go` takes the same addresses as the page does: a notification, a search result and a link in a message all lead there. `id` is the page's app id and `module` the server's.
- `Page::waiting` answers the number on the app's icon.
- An app that is there for some people alone calls `offer::asks` in `entry`. One that is worth setting up on a new computer adds a `SetupPart`. One that shows something over every app, as a ringing call, adds it with `workspace::over`.
- `app/src/apps.rs` lists the apps, `app/Cargo.toml` depends on them. Both are shared: change them in a commit of its own.

## Rules

- **The arrangement is fixed**: `side(cx)` on the left in the palette's color with `side_head`, `side_section`, `side_row` and `side_button`; `main_head(cx)` over the content; details in a pane on the right of the content. An app that has no list starts with `main_head`.
- **Colors by role, from `cx.paint()`.** Nothing names a color. Both modes and all five palettes come from there.
- **Every button has a name**: an icon alone is `icon_button(id, icon, label)`, whose label is read aloud and shown on hover. Give rows a `Role`. Everything works by keyboard.
- **Sizes come from the constructors**: `button`, `input(…, cx)` and `pick::Day::new` are 36 high, `small_button`, `small_input(…, cx)`, `small_choice_button` and `.small()` 28, for heads, toolbars, cards and lines. `icon_button` and `tiny_icon_button` for an icon alone, `glyph` for one inside a button, `side_input` for the search of a list on the left. `area(…, cx)` is a field of several lines, `pick::choice_field` a choice as wide as the fields around it. Never `.h(…)` of the component on a field of one line: it does nothing there.
- **A page of cards** is `Board`, or `pieces::ground(cx)` with `pieces::page(width)`, whose content begins under the title in the head; `pieces::middle(width)` is for a place without such a title. `pieces::group` with `pieces::choice` for lines of settings, `cards::listed` for a list of things, `pieces::tab` for tabs, `pieces::segment` for two to four choices, `pieces::app_tile` for an app, `pieces::tile` and `soft_tile` for another icon on a ground of its color. Look there before drawing one.
- **Look at the page before drawing a function**: what no button, link or menu of the newest page leads to is not carried over.
- **Over the list on the left** the one filled button is `side_main(id, cx)`, which stands out on every palette's color. A row's own menu is `on_row(id, group, …)`: it is seen under the pointer and with the keyboard's focus. A search in the head of the content is `pieces::finder`.
- **A button of no variant is the outlined one**, `.primary()` the one action of a place, `.danger()` what destroys. Never `.outline()`: the components mix its colors too dark. A field that cannot be written in is `field.off(…, cx)`, not `.disabled(…)`.
- **A line that may be longer than its room** is `ows_ui::cut::cut(text)` in something `.truncate()` or `.min_w_0()`: the framework alone ends Chinese in the middle of a letter. A date is asked for with `pick::date_field` in a `pick::Day`.
- **A dialog** is `parts::Ask`, `fields::panel` or, where it does more, `parts::framed(dialog, title, width)`: all have the same title and room. Enter in one of its fields does nothing in a `framed` one, unless it sets `.on_ok(…)` of its own. **A kind of file** is `ows_ui::kind::look` or `mark` everywhere.
- **`.named("…")`** names what the tour clicks. It needs a parent that is `.relative()`.
- **Texts** are `texts/en.json` and `texts/zh-CN.json`, ICU messages whose ids begin with the app's name. Take the page's wording from `modules/<module>/client/messages.ts` and its Chinese catalog. A test calls `ows_ui::texts::check`. `every_text_is_there` in `app` looks for every id the code asks for, and a tour fails when a screen asked for one that is in no catalog. The Chinese says 你.
- **Ask before what destroys or reaches others**: `parts::confirm`, and `parts::Ask` for a small form.
- **Every read shows waiting, nothing, failure with "Try again", and the content.** `Loaded<T>`, `parts::{waiting, waiting_rows, empty, failed}`.
- **A place in a window of its own**, beside the client's, is `ows_ui::apart::open_apart`. A route that is asked for in another window opens in the client's.
- **Voice** is `ows_ui::voice`: a `Recorder` in a composer and a `Player` for a recording. A tour has a pretended microphone, and no app opens a real one.
- **The assistant beside an app** is `ows_ui::beside::ask(Route::of(["copilot"]), window, cx)`, where the page opens its panel. A part that stands in another app's page is `ows_ui::inside`.
- **Until when nothing is to disturb the person** says `ows_ui::quiet::Quiet`.
- **What cannot be done here** opens in the browser with `open_in_browser(&route, cx)`, and says so. Nothing pretends.

## Calls

- Add a capability's id to `api/used/<module>.txt` and run `pnpm desktop:api`. Its types are then `ows_api::<module>::<Noun><Verb>` with `Input` and `Output`, and what is inside of those stands in a module of the capability's own: `drive.file.search` answers `ows_api::drive::file_search::File`. No name changes when the client calls something else.
- `cx.read::<C>(name, input, …)` for what a view shows: the kept answer first, then the new one. `cx.call::<C>` and `cx.call_in::<C>(window, …)` for everything else. `cx.work(|api| …, |view, answer, cx| …)` for several calls or files.
- `cx.follow(&["todos."], Self::read)` reads again when something changed. The kinds are the events' types.
- A field that `null` clears is `Option<Option<T>>` in an input: `None` leaves it, `Some(None)` clears it.
- Nothing blocks the main thread. Long blocking work, such as a file, is `work::apart`.
- A refusal's `message` is in the person's language already: `cx.problem(&error)`.

## The tour

`tests/tour.rs` of an app walks through all of it as a person, against a workspace that runs, and takes a picture of each step. It clicks what `named` names, types, and waits for what must appear. It leaves the workspace as it was.

```bash
OWS_TOUR=http://127.0.0.1:3010 OWS_TOUR_COOKIE=<a file with the session cookie> OWS_PICTURES=<directory> \
  cargo test -p ows-todos --test tour -- --include-ignored
```

A function is done when the tour has done it, the server has it, and someone has looked at its picture: in a light and in a dark palette, in English and in Chinese.

## Icons

Names of Google Material Symbols: those every app uses in `ui/icons/names.txt`, an app's own in `apps/<name>/icons.txt`. `node scripts/desktop-icons.mjs` copies them.

**An app and a kind of file have the page's own artwork**, never a symbol: the same script cuts it out of the page's sources into `ui/icons/app-*.svg` and `file-*.svg`. `pieces::app_mark` draws it in its colors, `app_tile` on a ground, `app_shape` names its one-color form for the rail and the lists on the left, and `kind::mark` is a file's. The four-pointed star, `pieces::star`, is the agents' and stands for nothing else.
