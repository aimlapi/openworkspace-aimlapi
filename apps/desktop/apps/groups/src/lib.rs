//! Groups: the groups of the organization, their conversations and collaborative inboxes, their members, and their
//! settings. The page's app is `modules/organization/client/GroupsApp.tsx`.

mod app;
mod conversations;
mod create;
mod faces;
mod group;
mod list;
mod members;
mod moderation;
mod settings;
mod shared;
mod spaces;
mod thread;

use ows_ui::{Entry, page};

pub fn entry() -> Entry {
    ows_ui::texts::add(
        include_str!("../texts/en.json"),
        include_str!("../texts/zh-CN.json"),
    );
    Entry {
        id: "groups",
        name: "groups.app.title",
        icon: "group",
        module: "organization",
        routes: &["groups"],
        pinned: false,
        admins: false,
        page: page!(app::Groups),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    #[test]
    fn texts_are_complete() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let files = fs::read_dir(folder).unwrap();
        let files: Vec<_> = files
            .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
            .collect();
        ows_ui::texts::check(
            include_str!("../texts/en.json"),
            include_str!("../texts/zh-CN.json"),
            &files.iter().map(String::as_str).collect::<Vec<_>>(),
            &["groups."],
        );
    }

    /// The code of a folder and of those in it.
    fn read(folder: &std::path::Path, code: &mut Vec<String>) {
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            if path.is_dir() {
                read(&path, code);
            } else {
                code.push(std::fs::read_to_string(path).unwrap());
            }
        }
    }

    /// The texts whose ids the code puts together while it runs: how each begins, and all that can follow. The rest
    /// comes from the code's own lists and from what the contracts of the server allow.
    const PUT_TOGETHER: &[(&str, &str)] = &[
        (
            "groups.app.filter.",
            "all favorite managed my_groups recent stars",
        ),
        (
            "groups.archiveVisibility.",
            "organization members managers owners_only",
        ),
        ("groups.joinPolicy.", "open ask invited_only"),
        ("groups.kind.", "user group"),
        ("groups.moderation.", "approved pending rejected"),
        ("groups.moderationPolicy.", "none new_members all_messages"),
        (
            "groups.postPolicy.",
            "owners managers members organization anyone",
        ),
        ("groups.role.", "owner manager member"),
        ("groups.spaces.", "none new existing"),
        ("groups.status.", "open in_progress resolved duplicate"),
        ("groups.subscription.", "each digest abridged none"),
    ];

    #[test]
    fn every_text_that_is_put_together_is_there() {
        let texts: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(include_str!("../texts/en.json")).unwrap();
        for (begins, all) in PUT_TOGETHER {
            for follows in all.split_whitespace() {
                let id = format!("{begins}{follows}");
                assert!(texts.contains_key(&id), "there is no text {id}");
            }
        }
        // One that comes later has to be added here, or it would be missed only by whoever reads the bare id.
        let mut code = vec![];
        read(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
            &mut code,
        );
        for word in code
            .iter()
            .flat_map(|code| code.split('"').skip(1).step_by(2))
        {
            let id = word.split_once('{').map(|(begins, _)| begins);
            let id =
                id.filter(|begins| begins.starts_with("groups.") && !begins.contains([' ', '/']));
            if let Some(begins) = id {
                let known = PUT_TOGETHER.iter().any(|(known, _)| *known == begins);
                assert!(known, "what can follow {begins} is not written down");
            }
        }
    }
}
