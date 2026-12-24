static void emit_external_url(ElarisLadybirdView const& handle) {
    if (!handle.bridge->callback)
        return;
    auto const& pending = handle.external_url;
    ElarisLadybirdEvent event{};
    event.kind = ELARIS_LADYBIRD_EXTERNAL_URL;
    event.view_id = handle.id;
    event.request_id = pending.id;
    event.value = pending.kind;
    event.text = pending.url.c_str();
    event.destination = pending.origin.c_str();
    event.selection = pending.application.c_str();
    handle.bridge->callback(handle.bridge->context, &event);
}

static void show_external_url(ElarisLadybirdView& handle, int32_t kind, std::string url, std::string origin,
                              std::string application, AK::Function<void(bool)> reply) {
    if (auto previous = std::exchange(handle.external_url.reply, {}))
        previous(false);
    handle.external_url = {++handle.bridge->next_request, kind,           AK::move(url), AK::move(origin),
                           AK::move(application),         AK::move(reply)};
    emit_external_url(handle);
}

// A navigation, crash or close declines the open request and removes any notice.
static void cancel_external_url(ElarisLadybirdView& handle) {
    if (!handle.external_url.kind)
        return;
    auto reply = std::exchange(handle.external_url.reply, {});
    handle.external_url = {};
    if (reply)
        reply(false);
    emit_external_url(handle);
}

extern "C" int32_t elaris_ladybird_reply_to_external_url(ElarisLadybirdView* handle, uint64_t request_id,
                                                         int32_t open) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("external link replies require the view owner thread");
    if (!request_id || handle->external_url.id != request_id)
        return succeed();
    auto reply = std::exchange(handle->external_url.reply, {});
    handle->external_url = {};
    emit_external_url(*handle);
    if (reply)
        reply(open == 1);
    return succeed();
}

extern "C" int32_t elaris_ladybird_reply_to_passkey(ElarisLadybirdView* handle, uint64_t request_id, int32_t choice) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("passkey replies require the view owner thread");
    // A reply to a step that is gone, or of another kind, is stale: the ceremony has moved on.
    if (choice < 0)
        handle->passkeys->cancel(request_id);
    else
        handle->passkeys->choose(request_id, static_cast<size_t>(choice));
    return succeed();
}

extern "C" int32_t elaris_ladybird_reply_to_passkey_pin(ElarisLadybirdView* handle, uint64_t request_id,
                                                        char const* pin) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("passkey replies require the view owner thread");
    if (!pin)
        handle->passkeys->cancel(request_id);
    else if (auto text = String::from_utf8(StringView{pin, strlen(pin)}); !text.is_error())
        handle->passkeys->submit_pin(request_id, text.release_value());
    else
        handle->passkeys->cancel(request_id);
    return succeed();
}
