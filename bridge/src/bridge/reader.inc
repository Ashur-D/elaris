// SPDX-License-Identifier: GPL-3.0-only

// The inspector also includes shadow trees and nested documents, even cross-origin. Only
// project the top document's rendered HTML, never arbitrary attributes, input values or URLs
// of resources. Bound both the walk and what crosses the bridge.
struct ReaderSnapshot {
    size_t remaining_nodes{16000};
    size_t remaining_bytes{1024 * 1024};

    bool append(JsonObject const& parent, JsonArray& output, unsigned depth = 0) {
        auto children = parent.get_array("children"sv);
        if (!children.has_value())
            return true;
        if (depth >= 48)
            return false;
        for (auto const& child : children->values()) {
            if (!remaining_nodes)
                return false;
            --remaining_nodes;
            if (!child.is_object())
                continue;
            auto const& node = child.as_object();
            if (node.has("pseudo-element"sv) || node.get_bool("invisible"sv).value_or(false))
                continue;
            auto type = node.get_string("type"sv).value_or({});
            auto visible = node.get_bool("visible"sv).value_or(false);
            JsonObject row;
            if (type == "text"sv && visible) {
                row.set("text"sv, node.get_string("text"sv).value_or({}));
            } else if (type == "element"sv &&
                       node.get_string("namespace"sv).value_or({}) == "http://www.w3.org/1999/xhtml"sv) {
                auto name = node.get_string("name"sv);
                if (!name.has_value() || name->bytes().size() > 64)
                    continue;
                auto tag = name->to_ascii_lowercase();
                if (tag.is_one_of("head"sv, "script"sv, "style"sv, "noscript"sv, "template"sv, "iframe"sv, "object"sv,
                                  "embed"sv, "form"sv, "input"sv, "textarea"sv, "select"sv, "button"sv, "dialog"sv,
                                  "nav"sv, "aside"sv, "footer"sv, "audio"sv, "video"sv, "canvas"sv))
                    continue;
                if (auto attrs = node.get_object("attributes"sv); attrs.has_value()) {
                    if (attrs->has("hidden"sv) || attrs->has("inert"sv) || attrs->has("contenteditable"sv) ||
                        attrs->get_string("aria-hidden"sv).value_or({}).equals_ignoring_ascii_case("true"sv))
                        continue;
                    auto role = attrs->get_string("role"sv).value_or({}).to_ascii_lowercase();
                    if (role.is_one_of("navigation"sv, "complementary"sv, "contentinfo"sv, "dialog"sv, "menu"sv,
                                       "toolbar"sv, "search"sv, "button"sv, "textbox"sv))
                        continue;
                    if (tag == "img"sv && visible) {
                        auto alt = attrs->get_string("alt"sv);
                        if (alt.has_value() && alt->bytes().size() <= 2048 &&
                            !role.is_one_of("none"sv, "presentation"sv))
                            row.set("text"sv, *alt);
                    } else if (tag == "a"sv) {
                        auto href = attrs->get_string("href"sv);
                        if (href.has_value() && href->bytes().size() <= 4096)
                            row.set("href"sv, *href);
                    } else if (role.is_one_of("article"sv, "main"sv)) {
                        tag = role;
                    }
                }
                JsonArray content;
                if (!append(node, content, depth + 1))
                    return false;
                if (content.is_empty() && !row.has("text"sv) && !(visible && tag == "br"sv))
                    continue;
                // A custom element can wrap the entire article. Retain only its light DOM.
                row.set("tag"sv, tag.contains('-') ? "div"_string : AK::move(tag));
                if (!content.is_empty())
                    row.set("children"sv, AK::move(content));
            } else {
                continue;
            }
            for (auto key : {"text"sv, "href"sv, "tag"sv}) {
                auto value = row.get_string(key);
                auto size = value.has_value() ? value->bytes().size() : 0;
                if (size > remaining_bytes)
                    return false;
                remaining_bytes -= size;
            }
            output.must_append(AK::move(row));
        }
        return true;
    }
};

static void cancel_reader(ElarisLadybirdView* handle) {
    auto request = AK::move(handle->reader);
    if (!request)
        return;
    request->timeout->stop();
    if (request->base_request.has_value())
        handle->view->on_resolved_dom_node_url.remove(*request->base_request);
    // Only the installed callback holds this token. A replacement belongs to somebody else.
    if (!request->tree_owner.expired())
        handle->view->on_received_dom_tree = nullptr;
}

static void finish_reader(ElarisLadybirdView* handle, std::string snapshot = {}) {
    if (!handle->reader)
        return;
    auto id = handle->reader->id;
    cancel_reader(handle);
    emit(handle, ELARIS_LADYBIRD_READER, AK::move(snapshot), 0, id);
}

static bool reader_available(ElarisLadybirdView* handle) {
    auto& view = *handle->view;
    return view.has_traversable() && view.traversable().display_page() && !view.has_devtools_client() &&
           !view.is_node_picker_active() && !handle->element_pick_wait && !view.on_received_dom_tree &&
           view.traversable().active_document().creation_url().scheme().is_one_of("http"sv, "https"sv);
}

extern "C" int32_t elaris_ladybird_request_reader(ElarisLadybirdView* handle, uint64_t request_id) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("reader view requires a view on the initialization thread");
    cancel_reader(handle);
    if (!request_id)
        return succeed();
    if (!reader_available(handle)) {
        emit(handle, ELARIS_LADYBIRD_READER, {}, 0, request_id);
        return succeed();
    }
    auto& view = *handle->view;
    auto current = [handle, request_id, weak = std::weak_ptr(handle->snapshot_generation)] {
        return !weak.expired() && handle->reader && handle->reader->id == request_id;
    };
    handle->reader = std::make_unique<ReaderRequest>();
    handle->reader->id = request_id;
    handle->reader->timeout = Core::Timer::create_single_shot(AK::Duration::from_seconds(5), [current, handle] {
        if (current())
            finish_reader(handle);
    });
    handle->reader->timeout->start();
    auto same_page = [handle, generation = *handle->snapshot_generation,
                      document = view.traversable().active_document().id()] {
        return generation == *handle->snapshot_generation && handle->view->has_traversable() &&
               handle->view->traversable().display_page() &&
               handle->view->traversable().active_document().id() == document;
    };
    // The tagged base-URL reply also drains older, untagged DOM replies on this page's IPC channel
    // before we claim the single tree callback.
    view.resolve_dom_node_url({}, ""_string, [=](ErrorOr<String> result) {
        if (!current())
            return;
        handle->reader->base_request.clear();
        if (result.is_error() || !same_page() || !reader_available(handle)) {
            finish_reader(handle);
            return;
        }
        auto owner = std::make_shared<u64>(request_id);
        handle->reader->tree_owner = owner;
        handle->view->on_received_dom_tree = [handle, owner, same_page,
                                              base = result.release_value()](JsonObject tree) {
            if (!handle->reader || handle->reader->id != *owner)
                return;
            JsonArray nodes;
            if (!same_page() || base.bytes().size() > 8192 || !ReaderSnapshot{}.append(tree, nodes)) {
                finish_reader(handle);
                return;
            }
            JsonObject payload;
            payload.set("base"sv, base);
            payload.set("nodes"sv, AK::move(nodes));
            auto json = payload.serialized().to_byte_string();
            finish_reader(handle, {json.characters(), json.length()});
        };
        handle->view->inspect_dom_tree();
    });
    // The view numbers its handlers in order but keeps the number to itself: ours is the newest.
    for (auto const& handler : view.on_resolved_dom_node_url)
        handle->reader->base_request = max(handler.key, handle->reader->base_request.value_or(0));
    return succeed();
}

// Only the length leaves the bridge. It is never below what the reader could show as prose.
extern "C" int32_t elaris_ladybird_measure_text(ElarisLadybirdView* handle) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("measuring text requires a view on the initialization thread");
    auto& view = *handle->view;
    if (!reader_available(handle))
        return succeed();
    view.request_internal_page_info(WebView::PageInfoType::Text)
        ->when_resolved([handle, weak = std::weak_ptr(handle->snapshot_generation),
                         generation = *handle->snapshot_generation,
                         document = view.traversable().active_document().id()](String const& text) {
            auto current = weak.lock();
            if (!current || *current != generation || !handle->view->has_traversable() ||
                handle->view->traversable().active_document().id() != document)
                return;
            int32_t length = 0;
            bool space = false;
            for (auto code_point : text.code_points()) {
                auto blank = is_ascii_space(code_point);
                if ((!blank || !space) && length < NumericLimits<int32_t>::max())
                    ++length;
                space = blank;
            }
            emit(handle, ELARIS_LADYBIRD_PAGE_TEXT, {}, length);
        });
    return succeed();
}
