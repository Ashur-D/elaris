// SPDX-License-Identifier: GPL-3.0-only

// An incomplete scan cannot establish ID uniqueness. Reject the whole pick at the limit.
static Optional<HashTable<String>> unique_element_ids(JsonObject const& tree) {
    size_t visited = 0;
    size_t elements = 0;
    HashTable<String> ids;
    HashTable<String> duplicates;
    Vector<JsonObject const*> pending;
    pending.append(&tree);
    while (!pending.is_empty()) {
        auto children = pending.take_last()->get_array("children"sv);
        if (!children.has_value())
            continue;
        for (auto const& child : children->values()) {
            if (++visited > 500'000)
                return {};
            if (!child.is_object() || child.as_object().get_string("type"sv).value_or({}) != "element"sv)
                continue;
            if (++elements > 100'000)
                return {};
            auto const& node = child.as_object();
            pending.append(&node);
            if (auto attributes = node.get_object("attributes"sv); attributes.has_value()) {
                auto id = attributes->get_string("id"sv);
                if (id.has_value() && id->bytes().size() <= 80 && ids.set(*id) != AK::HashSetResult::InsertedNewEntry)
                    duplicates.set(*id);
            }
        }
    }
    for (auto const& id : duplicates)
        ids.remove(id);
    return ids;
}

static bool picked_element_path(JsonObject const& parent, Web::UniqueNodeID target, JsonArray& path,
                                Vector<Web::UniqueNodeID>& nodes, HashTable<String> const& unique_ids, unsigned depth) {
    auto children = parent.get_array("children"sv);
    if (!children.has_value() || depth >= 64)
        return false;
    unsigned index = 0;
    for (auto const& child : children->values()) {
        if (!child.is_object())
            continue;
        auto const& node = child.as_object();
        if (node.has("pseudo-element"sv) || node.get_string("type"sv).value_or({}) != "element"sv)
            continue;
        ++index;
        bool picked = node.get_i64("id"sv) == target.value();
        if (!picked && !picked_element_path(node, target, path, nodes, unique_ids, depth + 1))
            continue;
        JsonObject step;
        auto tag = node.get_string("name"sv);
        if (!tag.has_value() || tag->bytes().size() > 64)
            return false;
        step.set("tag"sv, *tag);
        step.set("index"sv, index);
        if (auto attributes = node.get_object("attributes"sv); attributes.has_value()) {
            if (auto id = attributes->get_string("id"sv); id.has_value() && unique_ids.contains(*id))
                step.set("id"sv, *id);
            if (auto classes = attributes->get_string("class"sv); classes.has_value() && classes->bytes().size() <= 160)
                step.set("classes"sv, *classes);
        }
        auto node_id = node.get_i64("id"sv);
        if (!node_id.has_value())
            return false;
        nodes.append(Web::UniqueNodeID(*node_id));
        path.must_append(AK::move(step));
        return true;
    }
    return false;
}

static void request_element_overlay(ElarisWebView& view, Web::UniqueNodeID id) {
    JsonObject options;
    options.set("elarisOverlay"sv, true);
    view.inspect_dom_node(id, WebView::DOMNodeProperties::Type::Layout, {}, AK::move(options));
}

static bool element_document_current(ElarisLadybirdView& handle) {
    auto& view = *handle.view;
    return view.has_traversable() && view.traversable().display_page() &&
           handle.element_document == view.traversable().active_document().id();
}

static void preview_node(ElarisLadybirdView& handle, Web::UniqueNodeID id) {
    handle.element_overlay_node = id.value();
    request_element_overlay(*handle.view, id);
}

static void element_geometry(ElarisLadybirdView& handle, WebView::DOMNodeProperties result) {
    if (!element_document_current(handle) || !handle.element_overlay_node ||
        result.type != WebView::DOMNodeProperties::Type::Layout)
        return;
    JsonObject rect;
    auto const* layout = result.properties.is_object() ? &result.properties.as_object() : nullptr;
    auto node = layout ? layout->get_i64("overlayNode"sv) : Optional<i64>{};
    if (!node.has_value()) {
        // An engine without the overlay query inspected the node instead.
        handle.view->clear_inspected_dom_node();
        handle.view->highlight_dom_node(Web::UniqueNodeID(handle.element_overlay_node), {});
    } else if (*node != handle.element_overlay_node) {
        return;
    } else if (layout->get_bool("top"sv).value_or(false)) {
        for (auto key : {"x"sv, "y"sv, "width"sv, "height"sv})
            rect.set(key, layout->get_double_with_precision_loss(key).value_or(0));
    }
    auto json = rect.serialized().to_byte_string();
    emit(&handle, ELARIS_LADYBIRD_ELEMENT_OVERLAY, {json.characters(), json.length()}, 0, handle.element_preview);
}

static void end_element_preview(ElarisLadybirdView* handle) {
    auto& view = *handle->view;
    if (handle->element_preview) {
        view.on_received_dom_node_properties = nullptr;
        if (view.has_traversable() && view.traversable().display_page() && !view.has_devtools_client()) {
            if (handle->hovering_element)
                view.stop_node_picker();
            else
                view.clear_highlighted_dom_node();
            view.clear_inspected_dom_node();
        }
    }
    handle->element_preview = 0;
    handle->element_overlay_node = 0;
    handle->hovering_element = false;
    handle->element_document.clear();
    handle->picked_nodes.clear();
}

static bool cancel_element_pick(ElarisLadybirdView*);

extern "C" int32_t elaris_ladybird_preview_element(ElarisLadybirdView* handle, uint64_t request_id, int32_t depth,
                                                  int32_t x, int32_t y) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("element preview requires the initialization thread");
    auto& view = *handle->view;
    if (depth == -2) {
        cancel_element_pick(handle);
        end_element_preview(handle);
        return succeed();
    }
    if (!request_id || view.is_private() == WebView::IsPrivate::Yes || !view.has_traversable() ||
        !view.traversable().display_page() || view.has_devtools_client() || handle->inspector ||
        handle->element_pick_wait || (!handle->element_preview && view.on_received_dom_node_properties))
        return succeed();
    if (depth >= 0) {
        if (!element_document_current(*handle) || static_cast<size_t>(depth) >= handle->picked_nodes.size())
            return succeed();
    } else if (!handle->hovering_element) {
        if (view.is_node_picker_active())
            return succeed();
        end_element_preview(handle);
        handle->element_document = view.traversable().active_document().id();
        handle->hovering_element = true;
        using Pick = DevTools::DevToolsDelegate::NodePickerEvent;
        view.start_node_picker([handle](Pick event) {
            if (event.type == Pick::Type::Hovered && event.node_id.has_value() && element_document_current(*handle))
                preview_node(*handle, *event.node_id);
        });
    }
    if (!handle->element_preview) {
        view.on_received_dom_node_properties = [handle](WebView::DOMNodeProperties result) {
            element_geometry(*handle, AK::move(result));
        };
    }
    handle->element_preview = request_id;
    if (depth >= 0)
        preview_node(*handle, handle->picked_nodes[depth]);
    else
        view.node_picker_hover({x, y});
    return succeed();
}

static bool cancel_element_pick(ElarisLadybirdView* handle) {
    auto wait = AK::move(handle->element_pick_wait);
    if (!wait)
        return false;
    wait->stop();
    if (handle->view->has_traversable() && handle->view->traversable().display_page())
        handle->view->stop_node_picker();
    handle->view->on_received_dom_tree = nullptr;
    return true;
}

static void finish_element_pick(ElarisLadybirdView* handle, uint64_t request_id, std::string path = {}) {
    if (cancel_element_pick(handle))
        emit(handle, ELARIS_LADYBIRD_PICKED_ELEMENT, AK::move(path), 0, request_id);
}

static bool begin_element_pick(ElarisLadybirdView* handle, uint64_t request_id) {
    auto& view = *handle->view;
    if (view.is_private() == WebView::IsPrivate::Yes || !view.has_traversable() || !view.traversable().display_page() ||
        view.has_devtools_client() || handle->inspector || handle->element_pick_wait || view.is_node_picker_active() ||
        view.on_received_dom_tree)
        return false;
    auto scheme = view.traversable().active_document().creation_url().scheme();
    if (scheme != "https"sv && scheme != "http"sv)
        return false;
    handle->element_pick_wait = Core::Timer::create_single_shot(AK::Duration::from_seconds(5),
                                                                [weak = view.make_weak_ptr(), handle, request_id] {
                                                                    if (weak)
                                                                        finish_element_pick(handle, request_id);
                                                                });
    handle->element_pick_wait->start();
    return true;
}

static void read_element_path(ElarisLadybirdView* handle, uint64_t request_id, Web::UniqueNodeID target) {
    handle->view->on_received_dom_tree = [handle, request_id, target](JsonObject tree) {
        JsonArray path;
        Vector<Web::UniqueNodeID> nodes;
        if (!element_document_current(*handle)) {
            finish_element_pick(handle, request_id);
            return;
        }
        auto ids = unique_element_ids(tree);
        if (!ids.has_value() || !picked_element_path(tree, target, path, nodes, *ids, 0)) {
            finish_element_pick(handle, request_id);
            return;
        }
        if (handle->picked_nodes.is_empty())
            handle->picked_nodes = AK::move(nodes);
        auto json = path.serialized().to_byte_string();
        finish_element_pick(handle, request_id, {json.characters(), json.length()});
    };
    handle->view->inspect_dom_tree();
}

extern "C" int32_t elaris_ladybird_pick_element(ElarisLadybirdView* handle, uint64_t request_id, int32_t x, int32_t y) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("element picking requires a view on the initialization thread");
    end_element_preview(handle);
    if (!begin_element_pick(handle, request_id)) {
        emit(handle, ELARIS_LADYBIRD_PICKED_ELEMENT, {}, 0, request_id);
        return succeed();
    }
    auto& view = *handle->view;
    handle->element_document = view.traversable().active_document().id();
    using Pick = DevTools::DevToolsDelegate::NodePickerEvent;
    view.start_node_picker([handle, request_id](Pick pick) {
        if (pick.type != Pick::Type::Picked || !pick.node_id.has_value() || !element_document_current(*handle)) {
            finish_element_pick(handle, request_id);
            return;
        }
        read_element_path(handle, request_id, *pick.node_id);
    });
    view.node_picker_pick({x, y});
    return succeed();
}

extern "C" int32_t elaris_ladybird_recheck_element(ElarisLadybirdView* handle, uint64_t request_id, uint8_t depth) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("element recheck requires a view on the initialization thread");
    if (!element_document_current(*handle) || depth >= handle->picked_nodes.size() ||
        !begin_element_pick(handle, request_id)) {
        emit(handle, ELARIS_LADYBIRD_PICKED_ELEMENT, {}, 0, request_id);
        return succeed();
    }
    read_element_path(handle, request_id, handle->picked_nodes[depth]);
    return succeed();
}
