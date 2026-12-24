static AK::JsonObject accessibility_node_json(WebView::AccessibilityNodeData const& node,
                                              Gfx::IntRect const& bounds_in_viewport) {
    using Node = WebView::AccessibilityNodeData;
    AK::JsonObject object;
    object.set("id"sv, node.id);
    AK::JsonArray children;
    for (auto child : node.child_ids)
        children.must_append(child);
    object.set("children"sv, move(children));
    object.set("role"sv, MUST(String::from_utf16_with_replacement_character(node.role)));
    object.set("name"sv, node.name);
    auto const& details = *node.details;
    object.set("description"sv, details.description);
    object.set("value"sv, details.value);
    object.set("url"sv, details.url);
    AK::JsonArray bounds;
    for (auto value :
         {bounds_in_viewport.x(), bounds_in_viewport.y(), bounds_in_viewport.width(), bounds_in_viewport.height()})
        bounds.must_append(value);
    object.set("bounds"sv, move(bounds));
    object.set("focused"sv, node.is_focused);
    object.set("disabled"sv, node.is_disabled);
    object.set("heading_level"sv, node.heading_level);
    object.set("level"sv, node.hierarchical_level);
    object.set("live"sv, details.live);
    object.set("selected"sv, node.is_selected);
    object.set("checked"sv, static_cast<u8>(node.checked_state));
    object.set("expanded"sv, static_cast<u8>(node.expanded_state));
    object.set("pressed"sv, node.pressed_state == Node::PressedState::Pressed);
    object.set("editable"sv, node.is_editable);
    object.set("multiline"sv, node.is_multi_line);
    object.set("password"sv, node.is_password);
    object.set("read_only"sv, node.is_read_only);
    object.set("required"sv, node.is_required);
    object.set("invalid"sv, node.is_invalid);
    if (details.value_numeric.has_value())
        object.set("value_numeric"sv, *details.value_numeric);
    if (details.value_minimum.has_value())
        object.set("value_minimum"sv, *details.value_minimum);
    if (details.value_maximum.has_value())
        object.set("value_maximum"sv, *details.value_maximum);
    if (details.value_step.has_value())
        object.set("value_step"sv, *details.value_step);
    object.set("selection_start"sv, node.selection_start);
    object.set("selection_end"sv, node.selection_end);
    object.set("caret"sv, node.caret_offset);
    if (auto const& range = details.text_control_selection_utf16; range.has_value()) {
        AK::JsonArray selection;
        selection.must_append(range->start);
        selection.must_append(range->end);
        object.set("text_control_selection_utf16"sv, move(selection));
    }
    // The rest are left out at their defaults, which most nodes hold, so a large page's payload stays small.
    if (!details.language.is_empty())
        object.set("language"sv, details.language);
    if (!details.keybinding.is_empty())
        object.set("keybinding"sv, details.keybinding);
    if (node.is_multi_selectable)
        object.set("multi_selectable"sv, true);
    if (node.is_visited)
        object.set("visited"sv, true);
    if (details.column_span != 1)
        object.set("column_span"sv, details.column_span);
    if (details.row_span != 1)
        object.set("row_span"sv, details.row_span);
    if (details.cell_column_index >= 0)
        object.set("cell_column"sv, details.cell_column_index);
    if (details.table_row_index >= 0)
        object.set("table_row"sv, details.table_row_index);
    if (details.table_row_count >= 0)
        object.set("table_rows"sv, details.table_row_count);
    if (details.table_column_count >= 0)
        object.set("table_columns"sv, details.table_column_count);
    return object;
}

static void emit_accessibility(ElarisLadybirdView const& handle, int32_t kind, AK::JsonObject const& payload) {
    if (!handle.accessibility || !handle.id)
        return;
    auto json = payload.serialized().to_byte_string();
    emit(&handle, ELARIS_LADYBIRD_ACCESSIBILITY, std::string{json.characters(), json.length()}, kind);
}

// Adds a node and every node under it, since a node that moves takes its descendants' viewport bounds along.
static void append_accessibility_subtree(ElarisLadybirdView const& handle, i64 id, AK::HashTable<i64>& seen,
                                         AK::JsonArray& array) {
    auto const* node = handle.accessibility_tree.node(id);
    if (!node || seen.set(id) != AK::HashSetResult::InsertedNewEntry)
        return;
    array.must_append(accessibility_node_json(*node, handle.accessibility_tree.bounds_in_viewport(*node)));
    for (auto child : node->child_ids)
        append_accessibility_subtree(handle, child, seen, array);
}

static void request_whole_accessibility_tree(ElarisLadybirdView& handle) {
    handle.accessibility_whole_tree_pending = true;
    handle.view->request_accessibility_tree();
}

static void install_accessibility(ElarisLadybirdView& handle) {
    handle.view->on_accessibility_tree_received = [&handle](u64 sequence, auto const& tree) {
        if (!handle.accessibility)
            return;
        auto nodes = tree.decode();
        if (nodes.is_error())
            return;
        handle.accessibility_whole_tree_pending = false;
        handle.accessibility_tree.update_tree(nodes.release_value(), sequence);
        AK::JsonObject payload;
        payload.set("seq"sv, sequence);
        AK::JsonArray array;
        AK::HashTable<i64> seen;
        append_accessibility_subtree(handle, handle.accessibility_tree.root_id(), seen, array);
        payload.set("nodes"sv, move(array));
        emit_accessibility(handle, 1, payload);
    };
    handle.view->on_accessibility_tree_changed = [&handle](u64 base, u64 sequence, auto const& encoded_delta) {
        // Every change before the whole tree arrives is to a tree this view no longer holds.
        if (!handle.accessibility || handle.accessibility_whole_tree_pending)
            return;
        auto delta = encoded_delta.decode();
        auto removed_ids = delta.is_error() ? AK::Optional<AK::Vector<i64>>{}
                                            : handle.accessibility_tree.apply_delta(delta.value(), base, sequence);
        if (!removed_ids.has_value()) {
            request_whole_accessibility_tree(handle);
            return;
        }
        AK::JsonObject payload;
        payload.set("base"sv, base);
        payload.set("seq"sv, sequence);
        AK::JsonArray array;
        AK::HashTable<i64> seen;
        for (auto const& node : delta.value().changed_nodes)
            append_accessibility_subtree(handle, node.id, seen, array);
        payload.set("nodes"sv, move(array));
        AK::JsonArray removed;
        for (auto id : *removed_ids)
            removed.must_append(id);
        payload.set("removed"sv, move(removed));
        emit_accessibility(handle, 2, payload);
    };
    handle.view->on_accessibility_focus_changed = [&handle](i64 node) {
        AK::JsonObject payload;
        payload.set("focus"sv, node);
        emit_accessibility(handle, 3, payload);
    };
}

extern "C" int32_t elaris_ladybird_set_accessibility(ElarisLadybirdView* handle, int32_t enabled) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("accessibility requires the view owner thread");
    handle->accessibility = enabled != 0;
    if (handle->accessibility) {
        request_whole_accessibility_tree(*handle);
    } else {
        handle->accessibility_tree = {};
        handle->accessibility_whole_tree_pending = false;
    }
    return succeed();
}

extern "C" int32_t elaris_ladybird_accessibility_action(ElarisLadybirdView* handle, int64_t node, char const* action) {
    if (!handle || !on_owner_thread(handle->bridge) || !action)
        return fail("invalid accessibility action");
    auto name = AK::StringView{action, strlen(action)};
    if (!name.is_one_of("press"sv, "focus"sv, "scroll_into_view"sv))
        return fail("unknown accessibility action");
    handle->view->perform_accessibility_action(node, MUST(String::from_utf8(name)));
    return succeed();
}

extern "C" int32_t elaris_ladybird_accessibility_set_value(ElarisLadybirdView* handle, int64_t node, double value) {
    if (!handle || !on_owner_thread(handle->bridge) || !std::isfinite(value))
        return fail("invalid accessibility value");
    handle->view->perform_accessibility_action(node, "set_value"_string, value);
    return succeed();
}

extern "C" int32_t elaris_ladybird_accessibility_set_text(ElarisLadybirdView* handle, int64_t node, char const* text,
                                                          int32_t replace_selection) {
    if (!handle || !on_owner_thread(handle->bridge) || !text)
        return fail("invalid accessibility text");
    auto bytes = AK::StringView{text, strlen(text)};
    if (!Utf8View(bytes).validate())
        return fail("invalid accessibility text encoding");
    auto action = replace_selection ? "replace_selected_text"_string : "set_text"_string;
    handle->view->perform_accessibility_action(node, move(action), Utf16String::from_utf8(bytes));
    return succeed();
}

extern "C" int32_t elaris_ladybird_accessibility_select(ElarisLadybirdView* handle, int64_t node, int32_t start,
                                                        int32_t end) {
    if (!handle || !on_owner_thread(handle->bridge) || start < 0 || end < 0)
        return fail("invalid accessibility selection");
    auto const* target = handle->accessibility_tree.node(node);
    if (!target || target->is_password || target->is_disabled)
        return fail("invalid accessibility selection target");
    WebView::AccessibilityTextRange range{static_cast<u32>(start), static_cast<u32>(end)};
    if (target->details->text_control_selection_utf16.has_value()) {
        auto value = Utf16String::from_utf8(target->details->value);
        auto length = value.length_in_code_points();
        auto offset = [&](size_t index) {
            return static_cast<u32>(value.code_unit_offset_of(std::min(index, length)));
        };
        handle->view->perform_accessibility_action(
            node, "set_text_selection"_string, WebView::AccessibilityTextRange{offset(range.start), offset(range.end)});
    } else {
        handle->view->perform_accessibility_action(node, "set_document_selection"_string, range);
    }
    return succeed();
}
