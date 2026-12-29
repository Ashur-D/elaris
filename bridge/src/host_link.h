#pragma once

#include <LibWeb/DOM/Document.h>
#include <LibWeb/DOM/Element.h>
#include <LibWeb/HTML/AttributeNames.h>

#include "link_click.h"

namespace Elaris {

// Both DOM activation and mouse dispatch must agree. Ladybird's click lookup only reaches elements that
// create a hyperlink, even though SVG anchors also have activation behavior.
inline bool can_open_link(Web::DOM::Element const& element) {
    if (!element.creates_a_hyperlink() || element.has_attribute(Web::HTML::AttributeNames::download) ||
        element.is_editable_or_editing_host())
        return false;
    auto url = element.document().encoding_parse_url(element.get_attribute_value(Web::HTML::AttributeNames::href));
    return url.has_value() && url->scheme().is_one_of("http"sv, "https"sv, "file"sv);
}

} // namespace Elaris
