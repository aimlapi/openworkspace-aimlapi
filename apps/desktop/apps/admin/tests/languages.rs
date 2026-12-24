//! The language of the console while it is open, and an organization's own words in a language.

mod support;

use ows_ui::{Language, Workspace};
use support::{Walk, console, own};

fn change((look, language): (&str, Language)) {
    let Some(mut tour) = console("languages-change", look, language) else {
        return;
    };
    let other = match language {
        Language::Chinese => Language::English,
        _ => Language::Chinese,
    };
    // The names of settings come from the server, in the language that is asked for.
    tour.go("/files", "settings");
    assert!(tour.reach("change files.maxUploadMegabytes"));
    tour.shot("before");
    tour.update(|_, cx| Workspace::speak(other, cx));
    tour.later("after");
    assert!(tour.reach("change files.maxUploadMegabytes"));
    tour.update(|_, cx| Workspace::speak(language, cx));
    tour.later("back");
    tour.go("/p/region.settings", "parts");
    tour.later("regions");
    tour.go("/p/region.operations", "parts");
    tour.later("operations");
}
walks!(the_language, change);

fn pack((look, language): (&str, Language)) {
    let Some(mut tour) = console("languages-pack", look, language) else {
        return;
    };
    let mark = own(language);
    tour.go("/p/localization.packs", "parts");
    tour.later("all");
    // A language that is translated in part takes words only where the deployment manages its packs.
    let (partial, hello) = match language {
        Language::Chinese => ("fr-FR", "Bonjour"),
        _ => ("de-DE", "Hallo"),
    };
    let is_managed = tour.reach(&format!("manage {partial}"));
    let place = if is_managed { partial } else { "zh-CN" };
    let path = std::env::temp_dir().join(format!("pack-{mark}.json"));
    let text = |source: &str, text: &str| serde_json::json!({ "source": source, "text": text, "reviewed": true });
    let words = serde_json::json!({ "locale": place, "entries": {
        "walk.hello": text("Hello, {name}", &format!("{hello}, {{nom}}")),
        "walk.mark": text("Mark", &mark),
    } });
    std::fs::write(&path, words.to_string()).expect("a file");
    let manage = format!("manage {place}");
    tour.bring(&manage);
    tour.click(&manage);
    tour.wait("upload");
    tour.answer([path.clone()]);
    tour.click("upload");
    tour.wait("edit walk.hello");
    let _ = std::fs::remove_file(path);
    // The name that is filled in is another in the translation, which a check finds before anything is published.
    tour.click("check");
    tour.later("found");
    tour.bring("edit walk.hello");
    tour.step("edit walk.hello", "text", "edit");
    tour.fill("text", &format!("{hello}, {{name}}"));
    tour.agree();
    tour.bring("publish");
    tour.later("mended");
    tour.click("publish");
    tour.later("publish");
    if tour.sees("confirm") {
        tour.agree();
    }
    tour.settle("published");
}
walks!(an_own_pack, pack);
