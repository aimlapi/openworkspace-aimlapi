//! Hears from the system what changes in the synced folder: FSEvents, inotify or ReadDirectoryChangesW.
//!
//! It is a hint and no more. A path that comes is looked at again, everything is when the system lost count, and once
//! in an hour everything is in any case.

use notify::{
    Event, EventHandler, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _,
    event::ModifyKind,
};
use std::path::{Path, PathBuf};

/// Ends when it is dropped.
pub struct Watch {
    _watcher: RecommendedWatcher,
}

/// Turns what the system says into paths of the synced folder.
struct Ear<Tell> {
    /// The folder as the person named it, and as the system does.
    root: PathBuf,
    real: PathBuf,
    tell: Tell,
}

impl<Tell: Fn(Option<Vec<PathBuf>>) + Send + 'static> EventHandler for Ear<Tell> {
    fn handle_event(&mut self, event: notify::Result<Event>) {
        let Ok(event) = event else {
            (self.tell)(None);
            return;
        };
        if event.need_rescan() {
            (self.tell)(None);
            return;
        }
        if matches!(event.kind, EventKind::Access(_)) {
            return;
        }
        // Windows says of the folder itself that it changed whenever a name in it did, which is said of that name too.
        let is_echo = cfg!(windows) && matches!(event.kind, EventKind::Modify(ModifyKind::Any));
        let paths = event.paths.iter().filter_map(|path| {
            match path.strip_prefix(&self.real) {
                Ok(inner) if is_echo && inner.as_os_str().is_empty() => None,
                Ok(inner) => Some(self.root.join(inner)),
                // Something else in the folder that this one is in.
                Err(_) if path.parent() == self.real.parent() => None,
                Err(_) => Some(path.clone()),
            }
        });
        let paths: Vec<PathBuf> = paths.collect();
        if !paths.is_empty() {
            (self.tell)(Some(paths));
        }
    }
}

/// None where the system cannot watch the folder, as on some network disks. It is looked at more often then.
pub fn watch(root: &Path, tell: impl Fn(Option<Vec<PathBuf>>) + Send + 'static) -> Option<Watch> {
    let real = root.canonicalize().ok()?;
    let ear = Ear {
        root: root.to_owned(),
        real: real.clone(),
        tell,
    };
    let mut watcher = notify::recommended_watcher(ear).ok()?;
    watcher.watch(&real, RecursiveMode::Recursive).ok()?;
    if cfg!(windows)
        && let Some(outer) = real.parent()
    {
        // Windows says what happens in a folder, and does not say there that the folder itself got another name or
        // place. The folder it is in hears of that. Where that one cannot be watched, it is noticed at the next look.
        let _ = watcher.watch(outer, RecursiveMode::NonRecursive);
    }
    Some(Watch { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::mpsc::{self, Receiver},
        time::{Duration, Instant},
    };

    type Said = Option<Vec<PathBuf>>;

    /// A folder with a file and a folder in it, in a place where there are other things.
    fn watched(name: &str) -> (PathBuf, Watch, Receiver<Said>) {
        let outer = std::env::temp_dir().join(format!("ows-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&outer);
        let root = outer.join("Synced");
        fs::create_dir_all(root.join("Team")).unwrap();
        fs::write(root.join("Team/a.txt"), "a").unwrap();
        let (tell, said) = mpsc::channel();
        let watch = watch(&root, move |paths| drop(tell.send(paths))).expect("it can be watched");
        // macOS still speaks of what was just made, and later the more there is to do. Whatever is said of the last of
        // it comes after that, all at once.
        fs::write(root.join("last.txt"), "last").unwrap();
        hears(&said, "the last one made", &root.join("last.txt"));
        while said.recv_timeout(Duration::from_millis(500)).is_ok() {}
        (root, watch, said)
    }

    /// Everything that is said until this path is, or that the system lost count.
    #[track_caller]
    fn hears(said: &Receiver<Said>, act: &str, path: &Path) {
        let (start, mut all) = (Instant::now(), vec![]);
        while start.elapsed() < Duration::from_secs(20) {
            let Ok(paths) = said.recv_timeout(Duration::from_millis(200)) else {
                continue;
            };
            let is_it = paths.as_ref().is_none_or(|paths| {
                let mut paths = paths.iter();
                paths.any(|said| said.components().eq(path.components()))
            });
            all.push(paths);
            if is_it {
                return;
            }
        }
        panic!(
            "{act}: {} was to be said, and the system said {all:?}",
            path.display()
        );
    }

    #[test]
    fn a_file_that_is_written_is_said() {
        let (root, _watch, said) = watched("written");
        fs::write(root.join("Team/a.txt"), "more").unwrap();
        hears(&said, "written", &root.join("Team/a.txt"));
        fs::write(root.join("b.txt"), "new").unwrap();
        hears(&said, "made", &root.join("b.txt"));
    }

    #[test]
    fn a_folder_in_it_that_gets_another_name_is_said() {
        let (root, _watch, said) = watched("inner");
        fs::rename(root.join("Team"), root.join("Crew")).unwrap();
        hears(&said, "renamed in the folder", &root.join("Crew"));
    }

    #[test]
    fn the_folder_itself_that_gets_another_name_is_said() {
        let (root, _watch, said) = watched("moved");
        fs::rename(&root, root.with_file_name("Moved")).unwrap();
        hears(&said, "the folder renamed", &root);
    }

    #[test]
    fn the_folder_itself_that_is_removed_is_said() {
        let (root, _watch, said) = watched("removed");
        fs::remove_dir_all(&root).unwrap();
        hears(&said, "the folder removed", &root);
    }

    #[test]
    fn what_happens_beside_it_is_not_said() {
        let (root, _watch, said) = watched("beside");
        fs::write(root.with_file_name("Other.txt"), "other").unwrap();
        fs::create_dir(root.with_file_name("Others")).unwrap();
        let all: Vec<Said> =
            std::iter::from_fn(|| said.recv_timeout(Duration::from_secs(2)).ok()).collect();
        assert!(all.is_empty(), "the system said {all:?}");
    }
}
