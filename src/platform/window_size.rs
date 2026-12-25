// SPDX-License-Identifier: GPL-3.0-only

use crate::storage::Paths;
use crate::ui::{WINDOW_MIN_SIZE, theme::WINDOW_SIZE};
use serde::{Deserialize, Serialize};
use std::io;

const FILE: &str = "window-size.json";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct WindowSize {
    pub(crate) normal: (f32, f32),
    pub(crate) maximized: bool,
}

impl WindowSize {
    pub(crate) fn load(paths: &Paths) -> Option<Self> {
        let file = std::fs::File::open(paths.application_dir.join(FILE)).ok()?;
        let saved: Self = serde_json::from_reader(file).ok()?;
        saved.valid().then_some(saved)
    }

    fn valid(self) -> bool {
        let (width, height) = self.normal;
        (WINDOW_MIN_SIZE.0..=16384.).contains(&width)
            && (WINDOW_MIN_SIZE.1..=16384.).contains(&height)
    }

    pub(crate) fn observe(
        last: &mut Option<Self>,
        physical: (u32, u32),
        scale: f64,
        maximized: bool,
    ) {
        #[cfg(debug_assertions)]
        if crate::ui::gallery::requested() {
            return;
        }
        if physical.0 == 0 || physical.1 == 0 || !scale.is_finite() || scale <= 0. {
            return;
        }
        let normal = if maximized {
            last.map_or(WINDOW_SIZE, |size| size.normal)
        } else {
            (
                (f64::from(physical.0) / scale).round() as f32,
                (f64::from(physical.1) / scale).round() as f32,
            )
        };
        let next = Self { normal, maximized };
        if next.valid() {
            *last = Some(next);
        }
    }

    pub(crate) fn save(self, paths: &Paths) -> io::Result<()> {
        let temp = tempfile::NamedTempFile::new_in(&paths.application_dir)?;
        serde_json::to_writer(temp.as_file(), &self)?;
        temp.persist(paths.application_dir.join(FILE))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relaunch_keeps_normal_size_across_maximize() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_profile_root(dir.path());
        let mut last = WindowSize::load(&paths);
        assert_eq!(last, None);
        WindowSize::observe(&mut last, (1500, 1000), 1.25, false);
        last.unwrap().save(&paths).unwrap();
        let mut restored = WindowSize::load(&paths);
        assert_eq!(restored.unwrap().normal, (1200., 800.));
        assert!(!restored.unwrap().maximized);

        WindowSize::observe(&mut restored, (2560, 1400), 2., true);
        WindowSize::observe(&mut restored, (0, 0), 2., false);
        restored.unwrap().save(&paths).unwrap();
        let mut reopened = WindowSize::load(&paths);
        assert!(reopened.unwrap().maximized);
        assert_eq!(reopened.unwrap().normal, (1200., 800.));
        WindowSize::observe(&mut reopened, (1000, 700), 1., false);
        assert!(!reopened.unwrap().maximized);
        assert_eq!(reopened.unwrap().normal, (1000., 700.));
    }

    #[test]
    fn invalid_saved_sizes_do_not_override_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_profile_root(dir.path());
        for data in [
            "{",
            r#"{"normal":[0,0],"maximized":true}"#,
            r#"{"normal":[999999,800],"maximized":false}"#,
        ] {
            std::fs::write(dir.path().join(FILE), data).unwrap();
            assert_eq!(WindowSize::load(&paths), None);
        }
    }
}
