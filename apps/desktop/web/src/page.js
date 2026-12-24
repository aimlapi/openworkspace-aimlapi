// The client's own script in the workspace's page. On a Mac it runs in a world of its own, elsewhere in the page's, before
// the page's scripts. The client fills in what the script is given.
(() => {
  "use strict";
  // WebView2 runs the script in every frame. It is the page's alone, and leaves a frame before it looks at anything else.
  if (window.top !== window) return;
  const given = GIVEN;
  if (location.origin !== given.origin) return;
  // The client hears a message only behind the view's own word. Both functions are the engine's, whatever the page puts
  // in their place later, and the word stays out of what is made into JSON, which asks its objects how they are written.
  const { stringify } = JSON;
  const handlers = window.webkit?.messageHandlers;
  const channel = handlers?.client ?? handlers?.ipc ?? window.chrome?.webview;
  const post = channel?.postMessage.bind(channel);
  const say = (message) => post?.(`${given.word}${stringify(message)}`);

  // How the page starts, before the account's own choice arrives: without a flash of another language or mode.
  try {
    localStorage.setItem("open-workspace:locale", given.language);
    localStorage.setItem("ow.interface.theme", given.dark ? "dark" : "light");
  } catch { /* A page without storage only starts in its defaults. */ }

  // The page has one place in the client. What it opens beside its own places is the client's to open. A place that
  // ends with a slash is what lies under it, and not the place itself.
  const own = (hash) => given.places.some((place) => place.endsWith("/") ? hash.length > place.length + 2 && hash.startsWith(`#/${place}`)
    : hash === `#/${place}` || hash.startsWith(`#/${place}/`) || hash.startsWith(`#/${place}?`));
  let at = location.hash;
  window.addEventListener("hashchange", (event) => {
    const next = location.hash;
    if (next === at) return;
    if (own(next)) {
      at = next;
      say({ kind: "place", value: next });
      return;
    }
    event.stopImmediatePropagation();
    history.replaceState(history.state, "", at);
    say({ kind: "open", value: next });
  }, true);

  let title;
  let color;
  let looking = false;
  const look = () => {
    looking = false;
    if (document.title !== title) {
      title = document.title;
      say({ kind: "title", value: title.slice(0, 500) });
    }
    if (!document.body) return;
    const clear = "rgba(0, 0, 0, 0)";
    let now = getComputedStyle(document.body).backgroundColor;
    if (now === clear) now = getComputedStyle(document.documentElement).backgroundColor;
    if (now !== clear && now !== color) {
      color = now;
      say({ kind: "color", value: color });
    }
  };
  const soon = () => {
    if (looking) return;
    looking = true;
    setTimeout(look, 60);
  };
  const watch = () => {
    const observer = new MutationObserver(soon);
    observer.observe(document.head, { childList: true, subtree: true, characterData: true });
    observer.observe(document.documentElement, { attributes: true });
    if (document.body) observer.observe(document.body, { attributes: true });
    look();
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", watch); else watch();
  window.addEventListener("load", soon);

  // An input method's last word reaches a page only at the end in WebKit, and as one more update before it in the
  // engines the editors are written for: without that update their server keeps the letters it was composed from.
  if (given.webkit) {
    let composed = "";
    window.addEventListener("compositionupdate", (event) => { composed = event.data; }, true);
    window.addEventListener("compositionend", (event) => {
      if (event.data && event.data !== composed) {
        event.target.dispatchEvent(new CompositionEvent("compositionupdate", { data: event.data, bubbles: true, composed: true }));
      }
      composed = "";
    }, true);
  }

  // What the client shows itself is not shown twice. A sheet of this kind is not the page's to allow.
  if (given.hides.length) {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(`${given.hides.join(",")} { display: none !important; }`);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  }

  // What is only to be looked at scrolls, and hears of no press and no key. This is the first to hear them.
  if (given.still) {
    const stop = (event) => {
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    for (const kind of ["pointerdown", "pointerup", "mousedown", "mouseup", "click", "dblclick", "auxclick", "contextmenu",
      "touchstart", "touchend", "keydown", "keypress", "keyup", "beforeinput", "compositionstart", "paste", "cut", "drop", "dragstart"]) {
      window.addEventListener(kind, stop, { capture: true, passive: false });
    }
    return;
  }

  // An editor gathers what is typed for a moment before it counts it as a change.
  globalThis.openWorkspaceTouched = -1000;
  let touched = -1000;
  const touch = () => {
    globalThis.openWorkspaceTouched = performance.now();
    if (performance.now() - touched < 1000) return;
    touched = performance.now();
    say({ kind: "touched" });
  };
  for (const kind of ["keydown", "pointerdown", "paste", "drop"]) window.addEventListener(kind, touch, { capture: true, passive: true });
})();
