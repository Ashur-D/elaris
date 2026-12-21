#![cfg(target_os = "macos")]

#[allow(unsafe_code)]
mod group;
mod panel;
mod transaction;

pub use group::GlassGroupHost;
pub use panel::Panel;
pub use transaction::NoActions;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassStyle {
    #[default]
    Liquid,
    Frosted,
}

impl GlassStyle {
    pub fn resolved(self) -> Self {
        static LIQUID: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| objc2::runtime::AnyClass::get(c"NSGlassEffectView").is_some());
        if self == Self::Liquid && *LIQUID { Self::Liquid } else { Self::Frosted }
    }
}
