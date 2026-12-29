#pragma once

#include <AK/Types.h>

// What Elaris asks the page to do with a click on a link. The user chooses the keys for it, so Elaris decides from the
// click it sends rather than the engine from the keys held. The page still sees the keys that were really held.
namespace Elaris {

// Bits that Ladybird's KeyModifier leaves free, set on the mouse event next to the real modifiers. The compositor
// rejects a mouse event with bits it does not know and restarts, so peek-compositor.patch names these two as well.
inline constexpr unsigned open_link_in_peek = 1 << 5;
inline constexpr unsigned open_link_in_window = 1 << 6;

constexpr bool host_opens_link(unsigned modifiers) {
    return modifiers & (open_link_in_peek | open_link_in_window);
}

// The same for the DOM event of the click, in a bit above those Ladybird's MouseEventData::modifiers names. Script can
// neither read nor set it.
inline constexpr u16 dom_host_opens_link = 1 << 14;

} // namespace Elaris
