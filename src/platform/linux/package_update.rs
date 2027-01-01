// SPDX-License-Identifier: GPL-3.0-only

//! Detects in-place APT/DNF package replacements on Linux and coordinates a clean relaunch.
//!
//! Package managers replace `/usr/lib{,64}/elaris/{bin,lib,libexec,share}` through temporary files
//! and `rename()` while an older browser process is still running. On-demand helpers (such as
//! `ladybird-media`) can then launch against mismatched shared libraries until the browser
//! restarts. The on-disk checks are a best-effort consistency guard, not a package-manager lock.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, Thread};
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_secs(30);
const SETTLE_INTERVAL: Duration = Duration::from_secs(5);
const ROOT_UID: u32 = 0;

/// Device, inode, size, modification time and change time of one entry.
type Stamp = (u64, u64, u64, i64, i64, i64, i64);
type Tracked = [Stamp; TRACKED.len()];

#[derive(Debug, Eq, PartialEq)]
struct Fingerprint {
    tracked: Tracked,
    entries: BTreeMap<PathBuf, Stamp>,
}

/// Startup and poll paths, whether each is a directory and its required mode. The executable
/// comes first. Directory times reveal replacements of immediate children.
const TRACKED: [(&str, bool, u32); 10] = [
    ("bin/elaris", false, 0o555),
    ("lib/libelaris_ladybird.so", false, 0o444),
    ("libexec/ladybird-render", false, 0o555),
    ("libexec/ladybird-media", false, 0o555),
    ("libexec/ladybird-net", false, 0o555),
    ("libexec/ladybird-hub", false, 0o555),
    ("bin", true, 0o555),
    ("lib", true, 0o555),
    ("libexec", true, 0o555),
    ("share/Lagom", true, 0o555),
];

/// Lifecycle of a detected on-disk Linux package replacement.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Status {
    #[default]
    Idle,
    RestartRequired,
    Restarting,
}

/// Outcome of re-checking the package tree on the way to a coordinated restart.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RestartCheck {
    Ready,
    Updating,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Restart {
    #[default]
    Idle,
    Pending,
    Approved,
    HandoffsOnly,
}

impl Restart {
    fn allows_handoffs(self) -> bool {
        matches!(self, Self::Approved | Self::HandoffsOnly)
    }
}

#[derive(Debug, Default)]
struct Watcher {
    /// A replacement seen once, which counts when the next check finds it unchanged.
    pending: Option<Fingerprint>,
    confirmed: Option<Fingerprint>,
    dismissed: bool,
    restart: Restart,
}

impl Watcher {
    fn status(&self) -> Status {
        match self.confirmed {
            Some(_) if self.restart != Restart::Idle => Status::Restarting,
            Some(_) => Status::RestartRequired,
            None => Status::Idle,
        }
    }

    /// Applies one inspection of the disk. Returns whether what the user sees changed.
    fn observe(&mut self, found: Option<Fingerprint>) -> bool {
        if self.restart != Restart::Idle {
            return false;
        }
        if found.is_none() {
            return std::mem::take(self).confirmed.is_some();
        }
        if found == self.confirmed {
            self.pending = None;
            return false;
        }
        if found != self.pending {
            self.pending = found;
            return false;
        }
        // A later upgrade brings a dismissed notice back.
        let changed = self.confirmed.is_none() || self.dismissed;
        *self = Self {
            confirmed: found,
            ..Self::default()
        };
        changed
    }
}

/// The native package installation this process runs from.
struct Package {
    manager: &'static str,
    prefix: PathBuf,
    uid: u32,
    /// The tree at startup, unless it was already replaced by then.
    baseline: Option<Tracked>,
    watcher: Mutex<Watcher>,
    thread: OnceLock<Option<Thread>>,
}

static PACKAGE: OnceLock<Option<Package>> = OnceLock::new();

fn package() -> Option<&'static Package> {
    PACKAGE
        .get_or_init(|| {
            let (manager, prefix) =
                classify_executable(&std::env::current_exe().ok()?, env!("ELARIS_CHANNEL"))?;
            let running = fs::metadata("/proc/self/exe").ok()?;
            let mut package = Package::new(manager, prefix.into(), ROOT_UID);
            package.baseline = package
                .tracked()
                .filter(|[exe, ..]| (exe.0, exe.1) == (running.dev(), running.ino()));
            Some(package)
        })
        .as_ref()
}

impl Package {
    fn new(manager: &'static str, prefix: PathBuf, uid: u32) -> Self {
        Self {
            manager,
            prefix,
            uid,
            baseline: None,
            watcher: Mutex::default(),
            thread: OnceLock::new(),
        }
    }

    fn watcher(&self) -> MutexGuard<'_, Watcher> {
        self.watcher.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn executable(&self) -> PathBuf {
        self.prefix.join("bin/elaris")
    }

    /// Check the fixed set of paths before walking a replacement and again before launching it.
    fn tracked(&self) -> Option<Tracked> {
        stamp(&self.prefix, self.uid, true, 0o555)?;
        stamp(&self.prefix.join("share"), self.uid, true, 0o555)?;
        let mut found = Tracked::default();
        for (slot, (path, is_dir, mode)) in found.iter_mut().zip(TRACKED) {
            *slot = stamp(&self.prefix.join(path), self.uid, is_dir, mode)?;
        }
        Some(found)
    }

    /// A complete build on disk other than the running one.
    fn inspect(&self) -> Option<Fingerprint> {
        let tracked = self.tracked()?;
        if self.baseline == Some(tracked) {
            return None;
        }
        let mut entries = BTreeMap::new();
        for path in ["bin", "lib", "libexec", "share/Lagom"] {
            let library_uid = (path == "lib").then_some(self.uid);
            if !scan(&self.prefix.join(path), library_uid, &mut entries)? {
                return None;
            }
        }
        Some(Fingerprint { tracked, entries })
    }

    fn check(&self) {
        let found = self.inspect();
        let changed = self.watcher().observe(found);
        if changed {
            crate::engine::wake_all_windows();
        }
    }

    fn watch(&self) {
        loop {
            if self.watcher().pending.is_none() {
                thread::park_timeout(POLL_INTERVAL - SETTLE_INTERVAL);
            }
            self.check();
            // Focus changes can wake a parked thread, but never shorten the settling interval.
            thread::sleep(SETTLE_INTERVAL);
        }
    }

    fn nudge(&self) {
        if let Some(Some(thread)) = self.thread.get() {
            thread.unpark();
        }
    }

    /// Begins a restart, or approves the one begun, while the confirmed build is intact on disk.
    fn advance_restart(&self, approving: bool) -> RestartCheck {
        let found = self.inspect();
        let installed = self.executable().exists();
        let outcome = {
            let mut watcher = self.watcher();
            let expected = if approving {
                Restart::Pending
            } else {
                Restart::Idle
            };
            if watcher.restart != expected || watcher.confirmed.is_none() {
                return RestartCheck::Unavailable;
            }
            let ready = found == watcher.confirmed && watcher.pending.is_none();
            watcher.restart = match (ready, approving) {
                (false, _) => Restart::Idle,
                (true, false) => Restart::Pending,
                (true, true) => Restart::Approved,
            };
            if ready {
                RestartCheck::Ready
            } else if installed {
                RestartCheck::Updating
            } else {
                watcher.observe(None);
                RestartCheck::Unavailable
            }
        };
        if outcome == RestartCheck::Updating {
            self.nudge();
        }
        crate::engine::wake_all_windows();
        outcome
    }

    fn cancel_restart(&self) {
        let previous = std::mem::take(&mut self.watcher().restart);
        if previous != Restart::Idle {
            crate::engine::wake_all_windows();
        }
    }

    fn storage_failed(&self) {
        let mut watcher = self.watcher();
        if watcher.restart == Restart::Approved {
            watcher.restart = Restart::HandoffsOnly;
        }
    }

    fn approved_command(&self) -> std::io::Result<Command> {
        let found = self.inspect();
        // A second upgrade may replace the executable while the resource tree is being scanned.
        let unchanged = found
            .as_ref()
            .is_some_and(|tree| self.tracked() == Some(tree.tracked));
        let watcher = self.watcher();
        if !watcher.restart.allows_handoffs() || !unchanged || found != watcher.confirmed {
            return Err(std::io::Error::other(
                "package changed or restart no longer approved",
            ));
        }
        Ok(relaunch_command(&self.executable()))
    }
}

/// Captures the running native package installation before an upgrade can unlink `/proc/self/exe`.
pub(crate) fn capture_installation() {
    package();
}

/// The native Linux package manager that owns this installation, if any.
pub(crate) fn package_manager() -> Option<&'static str> {
    package().map(|package| package.manager)
}

/// Starts the background check on native APT/DNF installations.
pub(crate) fn start() {
    let Some(package) = package() else {
        return;
    };
    package.thread.get_or_init(|| {
        thread::Builder::new()
            .name("elaris-package-watch".to_owned())
            .spawn(move || package.watch())
            .map(|handle| handle.thread().clone())
            .inspect_err(|error| {
                elaris_core::log::warn!(
                    "platform",
                    "could not start Linux package update watcher: {error}"
                );
            })
            .ok()
    });
}

/// Checks without waiting for the next poll, as when a window regains focus.
pub(crate) fn nudge() {
    if let Some(package) = package() {
        package.nudge();
    }
}

#[cfg(test)]
thread_local! {
    static TEST_STATUS: std::cell::Cell<Option<Status>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn with_test_status<T>(status: Status, run: impl FnOnce() -> T) -> T {
    struct Reset(Option<Status>);
    impl Drop for Reset {
        fn drop(&mut self) {
            TEST_STATUS.set(self.0);
        }
    }
    let _reset = Reset(TEST_STATUS.replace(Some(status)));
    run()
}

pub(crate) fn status() -> Status {
    #[cfg(test)]
    if let Some(status) = TEST_STATUS.get() {
        return status;
    }
    package().map_or(Status::Idle, |package| package.watcher().status())
}

pub(crate) fn should_show_toast() -> bool {
    status() == Status::RestartRequired
        && !package().is_some_and(|package| package.watcher().dismissed)
}

/// Hides the notice in every window until another upgrade arrives.
pub(crate) fn dismiss_toast() {
    if let Some(package) = package() {
        package.watcher().dismissed = true;
        crate::engine::wake_all_windows();
    }
}

/// Holds the confirmed build for a restart if it is still intact on disk.
pub(crate) fn begin_restart() -> RestartCheck {
    package().map_or(RestartCheck::Unavailable, |package| {
        package.advance_restart(false)
    })
}

/// Checks again before the last window quits, so that a replacement that began while pages handled
/// `beforeunload` cancels the restart instead of exiting without a relaunch.
pub(crate) fn approve_restart() -> RestartCheck {
    package().map_or(RestartCheck::Unavailable, |package| {
        // current_exe() can now name an unlinked binary. Keep launches received during inspection.
        elaris_ui::defer_instance_handoffs(true);
        let check = package.advance_restart(true);
        if check != RestartCheck::Ready {
            elaris_ui::defer_instance_handoffs(false);
        }
        check
    })
}

pub(crate) fn cancel_restart() {
    if let Some(package) = package() {
        package.cancel_restart();
        elaris_ui::defer_instance_handoffs(false);
    }
}

/// Shutdown is irreversible. Suppress automatic restart, but still honor accepted launches.
pub(crate) fn storage_failed() {
    if let Some(package) = package() {
        package.storage_failed();
    }
}

/// Relaunch after engine shutdown and socket release. A handed-off launch can start the new instance.
pub(crate) fn finish() {
    let Some(package) = package() else {
        return;
    };
    if !package.watcher().restart.allows_handoffs() {
        return;
    }
    if elaris_ui::retry_instance_handoffs(|| package.approved_command())
        || package.watcher().restart != Restart::Approved
    {
        return;
    }
    let error = match package.approved_command() {
        Ok(mut command) => command.exec(),
        Err(error) => error,
    };
    elaris_core::log::error!("lifecycle", "package update relaunch failed: {error}");
}

/// Relaunch without replaying original CLI arguments so saved sessions restore normally.
fn relaunch_command(executable: &Path) -> Command {
    let mut command = Command::new(executable);
    command.env_remove("ELARIS_LADYBIRD_RESOURCE_DIR");
    command
}

/// The package manager and prefix of a native installation's executable.
fn classify_executable(path: &Path, channel: &str) -> Option<(&'static str, &'static str)> {
    if channel == "dev" {
        return None;
    }
    let path = path.to_str()?;
    // Linux marks the path of an executable that was already replaced.
    match path.strip_suffix(" (deleted)").unwrap_or(path) {
        "/usr/lib/elaris/bin/elaris" => Some(("APT", "/usr/lib/elaris")),
        "/usr/lib64/elaris/bin/elaris" => Some(("DNF", "/usr/lib64/elaris")),
        _ => None,
    }
}

/// Reads an entry that is no symlink, belongs to `uid`, has all of `mode` and that nobody else can
/// write or run with raised privileges.
fn stamp(path: &Path, uid: u32, is_dir: bool, mode: u32) -> Option<Stamp> {
    let meta = fs::symlink_metadata(path).ok()?;
    let kind = if is_dir {
        meta.is_dir()
    } else {
        meta.is_file()
    };
    (kind && safe_permissions(&meta, uid, mode)).then(|| metadata_stamp(&meta))
}

fn safe_permissions(meta: &fs::Metadata, uid: u32, mode: u32) -> bool {
    meta.uid() == uid && meta.mode() & (0o7022 | mode) == mode
}

fn metadata_stamp(meta: &fs::Metadata) -> Stamp {
    (
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
    )
}

fn is_package_temp_name(name: &str) -> bool {
    if name.ends_with(".dpkg-new") || name.ends_with(".dpkg-tmp") {
        return true;
    }
    // RPM extracts temporary files as `<name>;<8-hex-txid>` before renaming them into place.
    name.rsplit_once(';').is_some_and(|(_, suffix)| {
        suffix.len() == 8 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// Whether the tree holds a file, or `None` while unreadable or unpacking. Only lib/ must
/// contain the FFmpeg SONAMEs that Ladybird loads at runtime, directly in that directory.
fn scan(
    directory: &Path,
    library_uid: Option<u32>,
    entries: &mut BTreeMap<PathBuf, Stamp>,
) -> Option<bool> {
    const FFMPEG: [&str; 3] = ["libavcodec", "libavutil", "libswresample"];
    let mut found = [false; FFMPEG.len()];
    let mut has_file = false;
    for entry in fs::read_dir(directory).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        let name = name.to_str().unwrap_or_default();
        if is_package_temp_name(name) {
            return None;
        }
        let path = entry.path();
        let meta = entry.metadata().ok()?;
        if meta.is_dir() {
            has_file |= scan(&path, None, entries)?;
        } else if meta.is_file() {
            if let Some(uid) = library_uid
                && let Some((library, major)) = name.split_once("-ladybird.so.")
                && !major.is_empty()
                && major.bytes().all(|b| b.is_ascii_digit())
                && let Some(index) = FFMPEG.iter().position(|&lib| lib == library)
            {
                if !safe_permissions(&meta, uid, 0o444) {
                    return None;
                }
                found[index] = true;
            }
            has_file = true;
        } else {
            return None;
        }
        entries.insert(path, metadata_stamp(&meta));
    }
    Some(has_file && (library_uid.is_none() || !found.contains(&false)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    const BUNDLED_FFMPEG: [&str; 3] = [
        "libavcodec-ladybird.so.63",
        "libavutil-ladybird.so.61",
        "libswresample-ladybird.so.6",
    ];

    fn write_file(path: &Path, content: &[u8], mode: u32) {
        fs::write(path, content).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn make_package() -> (tempfile::TempDir, Package) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::set_permissions(root, fs::Permissions::from_mode(0o755)).unwrap();
        for sub in [
            "bin",
            "lib",
            "libexec",
            "share",
            "share/Lagom",
            "share/Lagom/ladybird",
        ] {
            let path = root.join(sub);
            fs::create_dir(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        write_file(&root.join("bin/elaris"), b"old-binary", 0o755);
        write_file(
            &root.join("lib/libelaris_ladybird.so"),
            b"old-bridge",
            0o644,
        );
        for library in BUNDLED_FFMPEG {
            write_file(&root.join("lib").join(library), b"ffmpeg", 0o644);
        }
        for helper in ["render", "media", "net", "hub"] {
            write_file(
                &root.join(format!("libexec/ladybird-{helper}")),
                b"helper",
                0o755,
            );
        }
        write_file(
            &root.join("share/Lagom/ladybird/about.html"),
            b"<p>ok</p>",
            0o644,
        );
        let mut package =
            Package::new("APT", root.to_path_buf(), fs::metadata(root).unwrap().uid());
        package.baseline = package.tracked();
        assert!(package.baseline.is_some(), "valid initial tree");
        (dir, package)
    }

    fn replace_file(path: &Path, content: &[u8], mode: u32) {
        let staged = path.with_extension("staging");
        write_file(&staged, content, mode);
        fs::rename(&staged, path).unwrap();
    }

    #[test]
    fn classifies_apt_and_dnf_paths_except_on_the_dev_channel() {
        for (manager, prefix) in [("APT", "/usr/lib/elaris"), ("DNF", "/usr/lib64/elaris")] {
            for suffix in ["", " (deleted)"] {
                let path = PathBuf::from(format!("{prefix}/bin/elaris{suffix}"));
                assert_eq!(classify_executable(&path, "dev"), None);
                for channel in ["stable", "beta"] {
                    assert_eq!(classify_executable(&path, channel), Some((manager, prefix)));
                }
            }
        }
        assert!(classify_executable(Path::new("/home/user/Elaris.AppImage"), "stable").is_none());
        assert!(classify_executable(Path::new("/app/bin/elaris"), "beta").is_none());
    }

    #[test]
    fn detects_package_temp_filenames_for_dpkg_and_rpm() {
        assert!(is_package_temp_name("elaris.dpkg-new"));
        assert!(is_package_temp_name("liblagom-web.so.0.dpkg-tmp"));
        assert!(is_package_temp_name("elaris;6948a1b2"));
        assert!(is_package_temp_name("liblagom-web.so.0;ABCDEF01"));
        assert!(!is_package_temp_name("elaris"));
        assert!(!is_package_temp_name("liblagom-web.so.0"));
        assert!(!is_package_temp_name("foo;short"));
        assert!(!is_package_temp_name("foo;zzzzzzzz"));
    }

    #[test]
    fn requires_each_bundled_ffmpeg_soname_before_restart() {
        let (dir, package) = make_package();
        let lib = dir.path().join("lib");
        replace_file(&package.executable(), b"upgrade", 0o755);
        for library in BUNDLED_FFMPEG {
            let path = lib.join(library);
            fs::remove_file(&path).unwrap();
            assert_eq!(package.inspect(), None, "missing {library}");
            let next = path.with_extension("100");
            write_file(&next, b"new-ffmpeg", 0o755);
            assert!(package.inspect().is_some(), "new major for {library}");
        }
    }

    #[test]
    fn only_safe_top_level_ffmpeg_sonames_count() {
        let (dir, package) = make_package();
        let lib = dir.path().join("lib");
        replace_file(&package.executable(), b"upgrade", 0o755);
        let codec = lib.join(BUNDLED_FFMPEG[0]);
        fs::create_dir(lib.join("nested")).unwrap();
        fs::rename(&codec, lib.join("nested").join(BUNDLED_FFMPEG[0])).unwrap();
        for name in [
            "libavcodec.so.63",
            "libavcodec-ladybird.so",
            "libavcodec-ladybird.so.63.1.102",
            "libavcodec-ladybird.so.bad",
        ] {
            write_file(&lib.join(name), b"other", 0o644);
        }
        assert_eq!(package.inspect(), None);
        write_file(&codec, b"writable", 0o666);
        assert_eq!(package.inspect(), None);
        fs::remove_file(&codec).unwrap();
        symlink(lib.join("libavcodec.so.63"), &codec).unwrap();
        assert_eq!(package.inspect(), None);
    }

    #[test]
    fn detects_binary_and_library_replacements_and_rejects_partial_or_unsafe_trees() {
        let (dir, mut package) = make_package();
        let root = dir.path();

        assert_eq!(package.inspect(), None);

        // Replacing only the bridge library without touching bin/elaris is still detected.
        replace_file(
            &root.join("lib/libelaris_ladybird.so"),
            b"new-bridge",
            0o644,
        );
        assert!(package.inspect().is_some());

        replace_file(&root.join("bin/elaris"), b"new-binary", 0o755);
        assert!(package.inspect().is_some());

        // Temp files in lib/, libexec/, or nested inside share/Lagom/ hold off detection.
        for temp in [
            "lib/liblagom-mediacodecs.so.0.dpkg-new",
            "libexec/ladybird-media;0123abcd",
            "share/Lagom/ladybird/about.html.dpkg-tmp",
        ] {
            let path = root.join(temp);
            write_file(&path, b"partial", 0o644);
            assert_eq!(
                package.inspect(),
                None,
                "expected temp entry {temp} to block detection"
            );
            fs::remove_file(&path).unwrap();
        }

        // An empty extra subdirectory inside share/Lagom does not break detection as long as
        // actual resource files exist, while removing all resource files does fail closed.
        let empty_subdir = root.join("share/Lagom/empty-dir");
        fs::create_dir(&empty_subdir).unwrap();
        assert!(package.inspect().is_some());
        fs::remove_dir(&empty_subdir).unwrap();

        // Missing required helpers, bridge library, or empty resource directory fail closed.
        for required in [
            ("libexec/ladybird-render", 0o755),
            ("libexec/ladybird-media", 0o755),
            ("libexec/ladybird-net", 0o755),
            ("libexec/ladybird-hub", 0o755),
            ("lib/libelaris_ladybird.so", 0o644),
            ("share/Lagom/ladybird/about.html", 0o644),
        ] {
            let path = root.join(required.0);
            fs::remove_file(&path).unwrap();
            assert_eq!(
                package.inspect(),
                None,
                "expected missing {} to fail closed",
                required.0
            );
            write_file(&path, b"restored", required.1);
        }

        // Unreadable/non-public executable modes (0o001), group-writable (0o775), and sticky/setuid
        // bits (0o1755) are all rejected.
        for bad_mode in [0o001, 0o775, 0o1755] {
            fs::set_permissions(
                root.join("bin/elaris"),
                fs::Permissions::from_mode(bad_mode),
            )
            .unwrap();
            assert_eq!(
                package.inspect(),
                None,
                "expected mode {bad_mode:o} to be rejected"
            );
        }
        fs::set_permissions(root.join("bin/elaris"), fs::Permissions::from_mode(0o755)).unwrap();

        // Symlinked executable is rejected.
        let target = root.join("bin/other");
        write_file(&target, b"other", 0o755);
        fs::remove_file(root.join("bin/elaris")).unwrap();
        symlink(&target, root.join("bin/elaris")).unwrap();
        assert_eq!(package.inspect(), None);

        // Wrong owner uid is rejected.
        fs::remove_file(root.join("bin/elaris")).unwrap();
        replace_file(&root.join("bin/elaris"), b"new-binary-2", 0o755);
        let owner = package.uid;
        package.uid = owner.wrapping_add(1);
        assert_eq!(package.inspect(), None);
        package.uid = owner;
        assert!(package.inspect().is_some());
    }

    #[test]
    fn nested_resources_must_settle_before_restart() {
        let (dir, package) = make_package();
        let about = dir.path().join("share/Lagom/ladybird/about.html");
        replace_file(&package.executable(), b"upgrade", 0o755);
        package.check();
        replace_file(&about, b"<p>v2</p>", 0o644);
        package.check();
        assert_eq!(package.watcher().status(), Status::Idle);
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Ready);

        fs::write(&about, b"<p>updated in place</p>").unwrap();
        assert_eq!(package.advance_restart(true), RestartCheck::Updating);
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Updating);
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Ready);
    }

    #[test]
    fn nested_resource_replacement_invalidates_an_approved_command() {
        let (dir, package) = make_package();
        replace_file(&package.executable(), b"upgrade", 0o755);
        package.check();
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Ready);
        assert_eq!(package.advance_restart(true), RestartCheck::Ready);
        assert!(package.approved_command().is_ok());

        let about = dir.path().join("share/Lagom/ladybird/about.html");
        replace_file(&about, b"<p>v2</p>", 0o644);
        assert!(package.approved_command().is_err());
    }

    #[test]
    fn watcher_waits_for_each_upgrade_to_settle() {
        let (_dir, package) = make_package();
        replace_file(&package.executable(), b"first", 0o755);
        let mut watcher = Watcher::default();

        // One sighting says nothing yet; a second identical one confirms it.
        assert!(!watcher.observe(package.inspect()));
        assert_eq!(watcher.status(), Status::Idle);
        assert!(watcher.observe(package.inspect()));
        assert_eq!(watcher.status(), Status::RestartRequired);

        // A later upgrade settles the same way and brings a dismissed notice back.
        watcher.dismissed = true;
        let first = package.inspect();
        replace_file(&package.executable(), b"second", 0o755);
        assert!(!watcher.observe(package.inspect()));
        assert_eq!(watcher.confirmed, first);
        assert!(watcher.observe(package.inspect()));
        assert_eq!(watcher.confirmed, package.inspect());
        assert!(!watcher.dismissed);

        // Nothing found on disk changes a restart under way.
        watcher.restart = Restart::Pending;
        assert!(!watcher.observe(None));
        assert_eq!(watcher.status(), Status::Restarting);

        // Uninstalling or rolling back clears the notice.
        watcher.restart = Restart::Idle;
        assert!(watcher.observe(None));
        assert_eq!(watcher.status(), Status::Idle);
    }

    #[test]
    fn relaunch_command_strips_resource_dir_and_passes_no_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("fake-elaris");
        write_file(
            &script,
            b"#!/bin/sh\nprintf 'argc=%s;res=%s' \"$#\" \"${ELARIS_LADYBIRD_RESOURCE_DIR:-unset}\"\n",
            0o755,
        );
        let mut command = relaunch_command(&script);
        assert!(command.get_args().next().is_none());
        assert!(command.get_envs().any(|(key, value)| {
            key == std::ffi::OsStr::new("ELARIS_LADYBIRD_RESOURCE_DIR") && value.is_none()
        }));
        let output = command.output().unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "argc=0;res=unset"
        );
    }

    #[test]
    fn handoff_requires_the_still_approved_package_for_every_launch() {
        let (_dir, package) = make_package();
        let executable = package.executable();
        replace_file(&executable, b"upgrade", 0o755);
        package.check();
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Ready);
        assert!(package.approved_command().is_err());
        assert_eq!(package.advance_restart(true), RestartCheck::Ready);
        let command = package.approved_command().unwrap();
        assert_eq!(command.get_program(), executable.as_os_str());
        assert!(command.get_args().next().is_none());
        package.cancel_restart();
        assert!(package.approved_command().is_err());

        assert_eq!(package.advance_restart(false), RestartCheck::Ready);
        assert_eq!(package.advance_restart(true), RestartCheck::Ready);
        replace_file(&executable, b"another-upgrade", 0o755);
        assert!(package.approved_command().is_err());
    }

    #[test]
    fn storage_failure_keeps_only_handoffs_to_the_approved_package() {
        let (_dir, package) = make_package();
        let executable = package.executable();
        replace_file(&executable, b"upgrade", 0o755);
        package.check();
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Ready);
        assert_eq!(package.advance_restart(true), RestartCheck::Ready);

        // Multiple windows may fail to flush during the same shutdown.
        package.storage_failed();
        package.storage_failed();
        assert_eq!(package.watcher().restart, Restart::HandoffsOnly);
        assert!(package.approved_command().is_ok());
        replace_file(&executable, b"second upgrade", 0o755);
        package.check();
        package.check();
        assert!(package.approved_command().is_err());
    }

    #[test]
    fn restart_waits_for_a_second_upgrade_to_settle() {
        let (dir, package) = make_package();
        let executable = dir.path().join("bin/elaris");
        assert_eq!(package.advance_restart(false), RestartCheck::Unavailable);

        replace_file(&executable, b"upgrade-1", 0o755);
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Unavailable);
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Ready);
        assert_eq!(package.watcher().status(), Status::Restarting);
        package.cancel_restart();
        assert_eq!(package.watcher().status(), Status::RestartRequired);

        // Newer files hold the restart off before and after the watcher first sees them.
        replace_file(&executable, b"upgrade-2-longer", 0o755);
        assert_eq!(package.advance_restart(false), RestartCheck::Updating);
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Updating);
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Ready);
        assert_eq!(package.advance_restart(true), RestartCheck::Ready);
        assert_eq!(package.watcher().restart, Restart::Approved);
        package.cancel_restart();
        assert_eq!(package.watcher().restart, Restart::Idle);

        // A package mid-unpack may still arrive, but an uninstalled one has nothing to start.
        fs::remove_file(dir.path().join("libexec/ladybird-media")).unwrap();
        assert_eq!(package.advance_restart(false), RestartCheck::Updating);
        fs::remove_file(&executable).unwrap();
        assert_eq!(package.advance_restart(false), RestartCheck::Unavailable);
        assert_eq!(package.watcher().status(), Status::Idle);
    }

    #[test]
    fn approval_cancels_when_the_package_changes_during_beforeunload() {
        let (dir, package) = make_package();
        let executable = dir.path().join("bin/elaris");
        replace_file(&executable, b"upgrade-1", 0o755);
        package.check();
        package.check();
        assert_eq!(package.advance_restart(false), RestartCheck::Ready);

        // Another package write lands while a page is handling beforeunload.
        replace_file(&executable, b"upgrade-2-during-close", 0o755);
        assert_eq!(package.advance_restart(true), RestartCheck::Updating);
        assert_eq!(package.watcher().status(), Status::RestartRequired);
        assert_eq!(package.watcher().restart, Restart::Idle);
    }
}
