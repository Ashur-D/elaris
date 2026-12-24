// SPDX-License-Identifier: GPL-3.0-only

static bool picked_element_path(JsonObject const& parent, Web::UniqueNodeID target, JsonArray& path, unsigned depth) {
    auto children = parent.get_array("children"sv);
    if (!children.has_value() || depth >= 64)
        return false;
    unsigned index = 0;
    for (auto const& child : children->values()) {
        if (!child.is_object())
            continue;
        auto const& node = child.as_object();
        if (node.get_string("type"sv).value_or({}) != "element"sv)
            continue;
        ++index;
        bool picked = node.get_i64("id"sv) == target.value();
        if (!picked && !picked_element_path(node, target, path, depth + 1))
            continue;
        JsonObject step;
        auto tag = node.get_string("name"sv);
        if (!tag.has_value() || tag->bytes().size() > 64)
            return false;
        step.set("tag"sv, *tag);
        step.set("index"sv, index);
        if (picked) {
            if (auto attributes = node.get_object("attributes"sv); attributes.has_value()) {
                if (auto id = attributes->get_string("id"sv); id.has_value() && id->bytes().size() <= 80)
                    step.set("id"sv, *id);
            }
        }
        path.must_append(AK::move(step));
        return true;
    }
    return false;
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

extern "C" int32_t elaris_ladybird_pick_element(ElarisLadybirdView* handle, uint64_t request_id, int32_t x, int32_t y) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("element picking requires a view on the initialization thread");
    auto& view = *handle->view;
    if (view.is_private() == WebView::IsPrivate::Yes || !view.has_traversable() || !view.traversable().display_page() ||
        view.has_devtools_client() || view.is_node_picker_active() || view.on_received_dom_tree) {
        emit(handle, ELARIS_LADYBIRD_PICKED_ELEMENT, {}, 0, request_id);
        return succeed();
    }
    auto const& document = view.traversable().active_document();
    auto scheme = document.creation_url().scheme();
    if (scheme != "https"sv && scheme != "http"sv) {
        emit(handle, ELARIS_LADYBIRD_PICKED_ELEMENT, {}, 0, request_id);
        return succeed();
    }
    handle->element_pick_wait = Core::Timer::create_single_shot(AK::Duration::from_seconds(5),
                                                                [weak = view.make_weak_ptr(), handle, request_id] {
                                                                    if (weak)
                                                                        finish_element_pick(handle, request_id);
                                                                });
    handle->element_pick_wait->start();
    using Pick = DevTools::DevToolsDelegate::NodePickerEvent;
    view.start_node_picker([handle, request_id, document_id = document.id()](Pick pick) {
        auto& view = *handle->view;
        if (pick.type != Pick::Type::Picked || !pick.node_id.has_value() ||
            view.traversable().active_document().id() != document_id) {
            finish_element_pick(handle, request_id);
            return;
        }
        view.on_received_dom_tree = [handle, request_id, document_id, target = *pick.node_id](JsonObject tree) {
            JsonArray path;
            if (handle->view->traversable().active_document().id() != document_id ||
                !picked_element_path(tree, target, path, 0)) {
                finish_element_pick(handle, request_id);
                return;
            }
            auto json = path.serialized().to_byte_string();
            finish_element_pick(handle, request_id, {json.characters(), json.length()});
        };
        view.inspect_dom_tree();
    });
    view.node_picker_pick({x, y});
    return succeed();
}
