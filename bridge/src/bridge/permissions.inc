static void emit_permission(ElarisLadybirdView const& handle, PendingPermission const* pending,
                            ElarisLadybirdEventKind kind, int32_t value) {
    if (!handle.bridge->callback)
        return;
    ElarisLadybirdEvent event{};
    event.kind = kind;
    event.view_id = handle.id;
    event.value = value;
    if (!pending) {
        handle.bridge->callback(handle.bridge->context, &event);
        return;
    }
    auto origin = pending->request.top_level_origin.serialize();
    auto key = Web::Permissions::to_string(pending->request.name);
    event.request_id = pending->id;
    auto key_bytes = AK::ByteString(key);
    // Keep the borrowed strings alive through the callback.
    auto origin_bytes = origin.to_byte_string();
    event.text = origin_bytes.characters();
    event.selection = key_bytes.characters();
    event.destination = pending->requesting_origin.c_str();
    handle.bridge->callback(handle.bridge->context, &event);
}

static void emit_permission_prompt(ElarisLadybirdView const& handle) {
    auto const* pending = handle.permissions.empty() ? nullptr : &handle.permissions.front();
    auto value = !pending ? 0 : pending->request.kind == WebView::PermissionPromptKind::Question ? 1 : 2;
    emit_permission(handle, pending, ELARIS_LADYBIRD_PERMISSION_PROMPT, value);
}

static void cancel_permissions(ElarisLadybirdView& handle) {
    if (handle.permissions.empty())
        return;
    auto pending = std::exchange(handle.permissions, {});
    for (auto& item : pending)
        item.reply(Web::Permissions::PromptOutcome::Cancelled);
    emit_permission_prompt(handle);
}

static WebView::CanonicalDocument const* active_permission_document(ElarisLadybirdView const& handle,
                                                                    Web::HTML::CrossProcessId document_id) {
    WebView::CanonicalDocument const* active = nullptr;
    handle.view->traversable().for_each_in_inclusive_subtree([&](auto const& navigable) {
        auto const& document = navigable.active_document();
        if (document.id() != document_id || !document.host())
            return IterationDecision::Continue;
        active = &document;
        return IterationDecision::Break;
    });
    return active;
}

static bool permission_still_pending(ElarisLadybirdView const& handle, PendingPermission const& pending) {
    if (handle.view->session().retired() || !active_permission_document(handle, pending.document))
        return false;
    if (pending.request.kind != WebView::PermissionPromptKind::Question)
        return true;
    auto const& manager = *handle.view->session().permission_manager;
    auto const& request = pending.request;
    return manager.decision_generation(request.name, request.top_level_origin) == pending.generation &&
           manager.effective_state(request.name, request.top_level_origin) == Web::Permissions::EffectiveState::Prompt;
}

static bool permission_supported_by_elaris(Web::Permissions::PermissionName name) {
    using enum Web::Permissions::PermissionName;
    return name == Camera || name == Geolocation || name == Microphone || name == Notifications;
}

static void discard_stale_permissions(ElarisLadybird& bridge) {
    for (auto* handle : bridge.views) {
        auto& prompts = handle->permissions;
        if (prompts.empty())
            continue;
        auto first = prompts.front().id;
        for (auto it = prompts.begin(); it != prompts.end();) {
            if (permission_still_pending(*handle, *it)) {
                ++it;
                continue;
            }
            auto reply = AK::move(it->reply);
            it = prompts.erase(it);
            reply(Web::Permissions::PromptOutcome::Cancelled);
        }
        if (prompts.empty() || prompts.front().id != first)
            emit_permission_prompt(*handle);
    }
}

// Whether the owning profile blocks this permission by default in `session`.
static bool blocked_by_policy(ElarisLadybird const& bridge, WebView::BrowsingSession& session,
                              Web::Permissions::PermissionName name) {
    if (&session == &WebView::Application::default_session())
        return bridge.blocked_by_default.contains(name);
    if (session.is_private() == WebView::IsPrivate::Yes)
        return (bridge.private_blocked ? *bridge.private_blocked : bridge.blocked_by_default).contains(name);
    auto policy = bridge.session_blocked.find(session.id());
    return policy == bridge.session_blocked.end() || policy->second.contains(name);
}

static Optional<Web::Permissions::PermissionName> permission_name(AK::StringView key) {
    return Web::Permissions::permission_name_from_string(key == "location"sv ? "geolocation"sv : key);
}

extern "C" int32_t elaris_ladybird_set_permission_default(ElarisLadybird* bridge, char const* key, int32_t blocked) {
    if (!bridge || !on_owner_thread(bridge) || !key || (blocked != 0 && blocked != 1))
        return fail("invalid default permission");
    if (auto name = permission_name({key, strlen(key)}); name.has_value()) {
        if (blocked)
            bridge->blocked_by_default.insert(*name);
        else
            bridge->blocked_by_default.erase(*name);
    }
    return succeed();
}

static Optional<WebView::PermissionDecision> permission_choice(int32_t choice) {
    if (choice == 1)
        return WebView::PermissionDecision::Allow;
    if (choice == 2)
        return WebView::PermissionDecision::Block;
    return {};
}

extern "C" int32_t elaris_ladybird_set_permission(ElarisLadybird* bridge, char const* site, char const* key,
                                                  int32_t choice) {
    if (!bridge || !on_owner_thread(bridge) || !site || !key || choice < 0 || choice > 2)
        return fail("invalid site permission");
    auto name = permission_name(AK::StringView{key, strlen(key)});
    auto url = URL::Parser::basic_parse(AK::StringView{site, strlen(site)});
    if (name.has_value() && url.has_value() && (url->scheme() == "http"sv || url->scheme() == "https"sv))
        WebView::Application::default_session().permission_manager->set_decision(*name, url->origin(),
                                                                                 permission_choice(choice));
    return succeed();
}

extern "C" int32_t elaris_ladybird_private_site_permission(ElarisLadybirdView* handle, char const* site,
                                                           char const* key, int32_t choice, int32_t* result) {
    if (!handle || !site || !key || !result || choice < -1 || choice > 2)
        return fail("invalid private site permission");
    if (!on_owner_thread(handle->bridge) || handle->view->is_private() != WebView::IsPrivate::Yes)
        return fail("private site permission requires a private view");
    auto name = permission_name(AK::StringView{key, strlen(key)});
    auto url = URL::Parser::basic_parse(AK::StringView{site, strlen(site)});
    if (!name.has_value() || !url.has_value() || (url->scheme() != "http"sv && url->scheme() != "https"sv))
        return fail("invalid private site permission");

    *result = -1;
    auto origin = url->origin();
    if (!origin.is_same_origin(handle->view->permission_origin()))
        return succeed();

    auto& manager = *handle->view->session().permission_manager;
    // An ordinary block binds private views. Do not store an Allow that could take effect only after it is lifted.
    if (choice >= 0) {
        auto const& ordinary = *WebView::Application::default_session().permission_manager;
        if (choice != 1 || ordinary.decision(*name, origin) != WebView::PermissionDecision::Block)
            manager.set_decision(*name, origin, permission_choice(choice));
    }
    auto decision = manager.decision(*name, origin);
    if (decision == WebView::PermissionDecision::Block)
        *result = 2;
    else
        *result = decision.has_value() ? 1 : 0;
    return succeed();
}

extern "C" int32_t elaris_ladybird_set_permissions(ElarisLadybird* bridge, char const* json) {
    if (!bridge || !on_owner_thread(bridge) || !json)
        return fail("invalid site permissions");
    if (bridge->permissions_initialized)
        return succeed();
    auto data = JsonValue::from_string(AK::StringView{json, strlen(json)});
    if (data.is_error() || !data.value().is_array())
        return fail("invalid site permission list");
    for (auto const& row : data.value().as_array().values()) {
        if (!row.is_array() || row.as_array().size() != 3)
            return fail("invalid site permission row");
        auto const& values = row.as_array();
        if (!values.at(0).is_string() || !values.at(1).is_string() || !values.at(2).get_i32().has_value())
            return fail("invalid site permission row");
    }
    auto& manager = *WebView::Application::default_session().permission_manager;
    for (auto name : Web::Permissions::PERMISSION_NAMES) {
        for (auto const& site : manager.site_decisions(name))
            manager.set_decision(name, site.origin, {});
    }
    for (auto const& row : data.value().as_array().values()) {
        auto const& values = row.as_array();
        auto site = values.at(0).as_string().to_byte_string();
        auto key = values.at(1).as_string().to_byte_string();
        elaris_ladybird_set_permission(bridge, site.characters(), key.characters(), values.at(2).get_i32().value());
    }
    bridge->permissions_initialized = true;
    return succeed();
}

extern "C" int32_t elaris_ladybird_reply_to_permission(ElarisLadybirdView* handle, uint64_t id, int32_t choice) {
    if (!handle || !on_owner_thread(handle->bridge) || choice < 0 || choice > 3)
        return fail("invalid permission response");
    if (handle->permissions.empty() || handle->permissions.front().id != id)
        return succeed();
    auto pending = AK::move(handle->permissions.front());
    handle->permissions.pop_front();
    using Outcome = Web::Permissions::PromptOutcome;
    auto outcome = Outcome::Cancelled;
    auto& manager = *handle->view->session().permission_manager;
    auto const& request = pending.request;
    auto before = manager.decision(request.name, request.top_level_origin);
    if (request.kind == WebView::PermissionPromptKind::Question && permission_still_pending(*handle, pending)) {
        if (choice == 1)
            outcome = Outcome::AllowAlways;
        else if (choice == 2)
            outcome = Outcome::Block;
        else if (choice == 3)
            outcome = Outcome::AllowOnce;
    }
    if (request.kind == WebView::PermissionPromptKind::SystemDeniedNotice)
        handle->view->did_show_permission_prompt(request);
    pending.reply(outcome);
    if (outcome != Outcome::Cancelled && &handle->view->session() == &WebView::Application::default_session() &&
        before != permission_choice(choice) &&
        manager.decision(request.name, request.top_level_origin) == permission_choice(choice))
        emit_permission(*handle, &pending, ELARIS_LADYBIRD_PERMISSION_SAVED, choice);
    emit_permission_prompt(*handle);
    return succeed();
}
