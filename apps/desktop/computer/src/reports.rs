//! What the client writes when it ends unexpectedly (decision 0138, item 10): the reason and the calls that led to it.
//! A report stays here until the person has read it and says what becomes of it.
//!
//! A release holds no names of functions, which would be a fifth of it. The report says where in the program each call
//! was, and `scripts/desktop-names.ts` puts the names there from the file that is kept beside every package.

use crate::{home, write_own};
use std::{
    fmt::Write,
    fs,
    panic::{self, PanicHookInfo},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// The longest report the workspace takes: `DESKTOP_REPORT_LENGTH` of the contract.
pub const LONGEST: usize = 16_000;
/// More than these are of no use to anybody. The oldest go.
const KEPT: usize = 5;
const FOLDER: &str = "reports";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    path: PathBuf,
    pub text: String,
}

impl Report {
    /// Once it was sent, or is not wanted.
    pub fn forget(&self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Watches over this run: whatever makes it end leaves a report in `folder`.
pub fn watch(folder: &Path) {
    let folder = folder.join(FOLDER);
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = keep(&folder, &describe(info, &calls()));
        before(info);
    }));
}

/// The client ends as it should. What went wrong in this run did not end it, so nobody is asked about it.
pub fn ended_well(folder: &Path) {
    for path in written(&folder.join(FOLDER)) {
        if name(&path).is_some_and(|(_, run)| run == std::process::id()) {
            let _ = fs::remove_file(path);
        }
    }
}

/// The last report of an earlier run, where one ended unexpectedly. Older ones say nothing more and go.
pub fn left(folder: &Path) -> Option<Report> {
    let mut paths = written(&folder.join(FOLDER));
    paths.retain(|path| name(path).is_some_and(|(_, run)| run != std::process::id()));
    let path = paths.pop()?;
    for older in paths {
        let _ = fs::remove_file(older);
    }
    let text = fs::read_to_string(&path).ok()?;
    Some(Report { path, text })
}

/// The calls that led here: each in which file of the program or the system, and how far from its beginning. Where the
/// program holds the names, as one made for its developers does, they follow.
fn calls() -> String {
    let mut calls = String::new();
    let mut at = 0;
    backtrace::trace(|frame| {
        if let Some((file, start)) = file_of(frame) {
            let _ = writeln!(calls, "{at:>4}: {file}+{:#x}", frame.ip() as usize - start);
        }
        at += 1;
        true
    });
    if cfg!(debug_assertions) {
        let names = std::backtrace::Backtrace::force_capture();
        let _ = write!(calls, "\n{names}");
    }
    calls
}

/// The client is always called the same, whatever its file is.
fn called(file: &Path, is_client: bool) -> String {
    if is_client {
        return "open-workspace".into();
    }
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}

/// The file that holds a call, and where it begins in the memory.
#[cfg(unix)]
fn file_of(frame: &backtrace::Frame) -> Option<(String, usize)> {
    use std::{ffi::CStr, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let find = |at: *const libc::c_void| {
        let mut found = MaybeUninit::<libc::Dl_info>::zeroed();
        // SAFETY: it writes a whole description where it answers something else than zero, and reads nothing at `at`.
        let found =
            unsafe { (libc::dladdr(at, found.as_mut_ptr()) != 0).then(|| found.assume_init()) }?;
        // SAFETY: the name is the system's own, and lasts as long as the file is loaded.
        let name =
            unsafe { (!found.dli_fname.is_null()).then(|| CStr::from_ptr(found.dli_fname)) }?;
        Some((name, found.dli_fbase as usize))
    };
    let (name, start) = find(frame.ip())?;
    let own = find(file_of as *const libc::c_void).is_some_and(|(_, own)| own == start);
    let name = Path::new(std::ffi::OsStr::from_bytes(name.to_bytes()));
    Some((called(name, own), start))
}
#[cfg(windows)]
fn file_of(frame: &backtrace::Frame) -> Option<(String, usize)> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    let start = frame
        .module_base_address()
        .filter(|start| !start.is_null())?;
    let mut name = [0; 1024];
    // SAFETY: the first asks for the program itself, and the second writes no more than there is room for.
    let (own, length) = unsafe {
        (
            GetModuleHandleW(null()),
            GetModuleFileNameW(start, name.as_mut_ptr(), name.len() as u32),
        )
    };
    let name = OsString::from_wide(&name[..length as usize]);
    Some((called(Path::new(&name), own == start), start as usize))
}

fn describe(info: &PanicHookInfo<'_>, trace: &str) -> String {
    let thread = std::thread::current();
    let text = format!(
        "Open Workspace {} on {} ({})\nThread {}\n{info}\n\n{trace}",
        ows_client::VERSION,
        ows_client::SYSTEM,
        std::env::consts::ARCH,
        thread.name().unwrap_or("without a name"),
    );
    plain(&text, home().as_deref())
}

/// Without the person's own folder, whose path holds their name, and no longer than what can be sent.
fn plain(text: &str, home: Option<&Path>) -> String {
    let home = home.map(|home| home.to_string_lossy().into_owned());
    let mut text = match home.filter(|home| home.len() > 1) {
        Some(home) => text.replace(&home, "~"),
        None => text.to_owned(),
    };
    // The contract counts UTF-16 units, of which a character has two at most, and never more than it has bytes.
    let end = text.floor_char_boundary(LONGEST);
    text.truncate(end);
    text
}

fn keep(folder: &Path, text: &str) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.unwrap_or_default().as_millis();
    let path = folder.join(format!("{now}-{}.txt", std::process::id()));
    // One failure often leads to others. The first says why.
    let of_this_run = |path: &PathBuf| name(path).is_some_and(|(_, run)| run == std::process::id());
    if written(folder).iter().any(of_this_run) {
        return Ok(());
    }
    write_own(&path, text)?;
    let all = written(folder);
    for old in all.iter().take(all.len().saturating_sub(KEPT)) {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

/// When it was written, and by which run.
fn name(path: &Path) -> Option<(u128, u32)> {
    let (at, run) = path.file_stem()?.to_str()?.split_once('-')?;
    Some((at.parse().ok()?, run.parse().ok()?))
}

/// The reports there are, the oldest first.
fn written(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths: Vec<_> = entries
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "txt") && name(path).is_some())
        .collect();
    paths.sort_by_key(|path| name(path));
    paths
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn a_report_names_no_person_and_can_be_sent() {
        let text = plain(
            "at /srv/ada/code/x.rs, in /srv/ada/Drive",
            Some(Path::new("/srv/ada")),
        );
        assert_eq!(text, "at ~/code/x.rs, in ~/Drive");
        let long = plain(&"\u{4f60}".repeat(LONGEST), None);
        assert!(long.len() <= LONGEST && long.chars().all(|letter| letter == '\u{4f60}'));
    }

    #[test]
    fn a_run_that_ended_leaves_one_report_and_one_that_went_on_none() {
        let folder = Folder::new("reports");
        let reports = folder.0.join(FOLDER);
        fs::create_dir_all(&reports).unwrap();
        for (at, run) in [(1, 11), (3, 13), (2, 12)] {
            fs::write(
                reports.join(format!("{at}-{run}.txt")),
                format!("run {run}"),
            )
            .unwrap();
        }
        fs::write(reports.join("notes.txt"), "the person's").unwrap();
        // This run failed somewhere and went on.
        keep(&reports, "first").unwrap();
        keep(&reports, "what followed").unwrap();
        assert_eq!(written(&reports).len(), 4);
        ended_well(&folder.0);

        let found = left(&folder.0).unwrap();
        assert_eq!(found.text, "run 13");
        found.forget();
        assert_eq!(left(&folder.0), None, "the older ones went with it");
        assert!(reports.join("notes.txt").exists());
    }

    #[test]
    fn a_failure_is_written_with_its_reason() {
        let folder = Folder::new("failure");
        // The hook is the whole process's: a process of its own fails.
        if std::env::var_os("OWS_FAIL_IN").is_none() {
            let program = std::env::current_exe().unwrap();
            let ended = std::process::Command::new(program)
                .args([
                    "--exact",
                    "reports::tests::a_failure_is_written_with_its_reason",
                ])
                .env("OWS_FAIL_IN", &folder.0)
                .output()
                .unwrap();
            assert!(!ended.status.success());
            let report = left(&folder.0).expect("a report");
            assert!(
                report.text.starts_with("Open Workspace "),
                "{}",
                report.text
            );
            assert!(report.text.contains("the reason"), "{}", report.text);
            // Where in the program it was: `scripts/desktop-names.ts` finds the names by this.
            let own = |line: &str| line.contains(": open-workspace+0x");
            assert!(report.text.lines().any(own), "{}", report.text);
            return;
        }
        watch(Path::new(&std::env::var_os("OWS_FAIL_IN").unwrap()));
        panic!("the reason");
    }
}
