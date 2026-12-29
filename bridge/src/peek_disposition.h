#pragma once

#include <LibWebCommon/HTML/ActivateTab.h>

namespace Elaris {

// Private to Elaris's build of LibWebView. These values never cross Ladybird IPC.
inline constexpr auto peek_disposition = static_cast<Web::HTML::ActivateTab>(2);
inline constexpr auto mini_disposition = static_cast<Web::HTML::ActivateTab>(3);
inline constexpr auto window_disposition = static_cast<Web::HTML::ActivateTab>(4);

} // namespace Elaris
