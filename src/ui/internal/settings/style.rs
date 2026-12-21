// SPDX-License-Identifier: GPL-3.0-only

//! Shared Settings metrics. Keep the page-specific treatment out of global theme defaults.

use crate::ui::internal::PageContext;
use crate::ui::theme;

pub(super) fn configure_controls(cx: &mut PageContext) {
    cx.kit.c.border_base = cx.theme.separator;
    if !cx.reduced_motion {
        cx.kit.motion.hover = Some((theme::HOVER_ENTER, theme::HOVER_EXIT));
    }
}
