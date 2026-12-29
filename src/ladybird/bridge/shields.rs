// SPDX-License-Identifier: GPL-3.0-only

//! Only the Shields worker creates a prepared file. The engine borrows it to open a matcher
//! and the page processes receive duplicates of the same immutable file.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

use aws_lc_rs::{digest, hmac, rand};
use tempfile::NamedTempFile;

use super::ffi;

const TAG: usize = 32;
const ID: usize = 32;
const MAX_BYTES: u64 = 256 * 1024 * 1024;
const ENGINE: &str = env!("ELARIS_LADYBIRD_COMMIT");

#[derive(Default)]
pub struct ShieldsRules {
    source: CString,
    file: Option<File>,
}

impl From<CString> for ShieldsRules {
    fn from(source: CString) -> Self {
        Self { source, file: None }
    }
}

impl std::ops::Deref for ShieldsRules {
    type Target = CStr;

    fn deref(&self) -> &CStr {
        &self.source
    }
}

impl PartialEq for ShieldsRules {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
    }
}

impl Eq for ShieldsRules {}

impl ShieldsRules {
    /// Private picker rules never enter the profile cache.
    pub fn private(source: CString) -> Self {
        let file = prepare(source.as_bytes(), false);
        Self { source, file }
    }

    /// Publish before writing the cache so storage never holds up a new policy.
    pub fn prepare(source: CString, root: &Path, read_only: bool, publish: impl FnOnce(Self)) {
        let bytes = source.as_bytes();
        if bytes.is_empty() {
            publish(source.into());
            if !read_only && Cache::open(root, true, &[]).is_ok() {
                let _ = std::fs::remove_file(root.join("compiled"));
            }
            return;
        }
        let cache = Cache::open(root, read_only, bytes).ok();
        if let Some(file) = cache.as_ref().and_then(|cache| cache.load().ok()) {
            publish(Self {
                source,
                file: Some(file),
            });
            return;
        }
        let file = prepare(bytes, false);
        let save = cache
            .filter(|_| !read_only)
            .and_then(|cache| Some((cache, file.as_ref()?.try_clone().ok()?)));
        publish(Self { source, file });
        if let Some((cache, file)) = save {
            let _ = cache.save(&file);
        }
    }

    pub(super) fn fd(&self) -> i32 {
        self.file.as_ref().map_or(-1, AsRawFd::as_raw_fd)
    }
}

fn prepare(data: &[u8], compiled: bool) -> Option<File> {
    // SAFETY: the bridge borrows this slice only for the call. Compiled input has passed
    // authentication in Cache::load. A successful call transfers an immutable descriptor.
    let fd =
        unsafe { ffi::elaris_ladybird_prepare_shields(data.as_ptr(), data.len(), compiled.into()) };
    (fd >= 0).then(|| unsafe { File::from_raw_fd(fd) })
}

// Same-version adblock-rust data skips FlatBuffer verification. A checksum stored with
// the snapshot cannot authenticate it. Keep the key in the private profile outside the
// list directory, and only ever sign immutable output of the local compiler.
struct Cache<'a> {
    root: &'a Path,
    key: hmac::Key,
    id: digest::Digest,
}

fn private_file(path: &Path) -> io::Result<File> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.mode() & 0o077 != 0
        || meta.uid() != unsafe { libc::geteuid() }
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(file)
}

impl<'a> Cache<'a> {
    fn open(root: &'a Path, read_only: bool, rules: &[u8]) -> io::Result<Self> {
        if ENGINE.is_empty() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let profile = root.parent().ok_or(io::ErrorKind::InvalidInput)?;
        for dir in [profile, root] {
            let meta = dir.symlink_metadata()?;
            if !meta.is_dir()
                || meta.mode() & 0o077 != 0
                || meta.uid() != unsafe { libc::geteuid() }
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        let path = profile.join("Shields.key");
        let mut secret = zeroize::Zeroizing::new([0; 32]);
        match private_file(&path) {
            Ok(mut file) if file.metadata()?.len() == 32 => file.read_exact(secret.as_mut())?,
            Err(error) if !read_only && error.kind() == io::ErrorKind::NotFound => {
                rand::fill(secret.as_mut()).map_err(|_| io::ErrorKind::Other)?;
                let mut temp = NamedTempFile::new_in(profile)?;
                temp.write_all(secret.as_ref())?;
                temp.persist_noclobber(path)?;
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
        let mut id = digest::Context::new(&digest::SHA256);
        id.update(b"Elaris Shields v1/");
        id.update(ENGINE.as_bytes());
        id.update(rules);
        Ok(Self {
            root,
            key: hmac::Key::new(hmac::HMAC_SHA256, secret.as_ref()),
            id: id.finish(),
        })
    }

    fn load(&self) -> io::Result<File> {
        let mut file = private_file(&self.root.join("compiled"))?;
        let mut tag = [0; TAG];
        let mut id = [0; ID];
        file.read_exact(&mut tag)?;
        file.read_exact(&mut id)?;
        let size = file.metadata()?.len().saturating_sub((TAG + ID) as u64);
        if id != self.id.as_ref() || !(1..=MAX_BYTES).contains(&size) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut data = vec![0; ID + size as usize];
        data[..ID].copy_from_slice(&id);
        file.read_exact(&mut data[ID..])?;
        hmac::verify(&self.key, &data, &tag).map_err(|_| io::ErrorKind::InvalidData)?;
        prepare(&data[ID..], true).ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    fn save(&self, file: &File) -> io::Result<()> {
        let size = file.metadata()?.len();
        if size > MAX_BYTES {
            return Ok(());
        }
        let mut data = vec![0; size as usize + ID];
        data[..ID].copy_from_slice(self.id.as_ref());
        file.read_exact_at(&mut data[ID..], 0)?;
        let mut temp = NamedTempFile::new_in(self.root)?;
        temp.write_all(hmac::sign(&self.key, &data).as_ref())?;
        temp.write_all(&data)?;
        temp.persist(self.root.join("compiled"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{DirBuilderExt, symlink};

    #[test]
    fn snapshots_require_the_original_profile_rules_and_authenticated_bytes() {
        let temp = tempfile::tempdir().unwrap();
        let [first, other] = ["one", "two"].map(|name| {
            let path = temp.path().join(name).join("Shields");
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&path)
                .unwrap();
            path
        });
        let source = c"||ads.example^";
        let prepare = |root: &Path, private| {
            ShieldsRules::prepare(source.to_owned(), root, private, |rules| {
                assert!(rules.file.is_some())
            });
        };
        let load = |root: &Path| Cache::open(root, true, source.to_bytes()).unwrap().load();
        let path = first.join("compiled");
        prepare(&first, true);
        assert!(!path.exists() && !first.parent().unwrap().join("Shields.key").exists());

        prepare(&first, false);
        let file = load(&first).unwrap();
        assert!(file.write_at(b"x", 0).is_err());
        assert!(file.set_len(0).is_err());
        assert!(
            Cache::open(&first, true, b"||changed.example^")
                .unwrap()
                .load()
                .is_err()
        );

        prepare(&other, false);
        fs::copy(&path, other.join("compiled")).unwrap();
        assert!(load(&other).is_err());
        let mut data = fs::read(&path).unwrap();
        *data.last_mut().unwrap() ^= 1;
        fs::write(&path, &data).unwrap();
        assert!(load(&first).is_err());
        prepare(&first, true);
        assert_eq!(fs::read(&path).unwrap(), data);
        prepare(&first, false);
        assert!(load(&first).is_ok());
        fs::write(&path, b"truncated").unwrap();
        assert!(load(&first).is_err());
        ShieldsRules::prepare(CString::default(), &first, false, |rules| {
            assert!(rules.file.is_none())
        });
        assert!(!path.exists());
        symlink(other.join("compiled"), &path).unwrap();
        assert!(load(&first).is_err());
    }
}
