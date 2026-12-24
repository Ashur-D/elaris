// SPDX-License-Identifier: GPL-3.0-only
// Included after create_view so extension popups can use the same adoption path as web popups.

static bool extension_session(ElarisLadybirdView const& handle) {
    return handle.view->session().extensions_enabled();
}

static bool extension_eligible(ElarisLadybirdView const* handle) {
    return handle && handle->id && extension_session(*handle) && !handle->view->is_extension_popup() &&
           !handle->view->extension_sidebar_window().has_value();
}

void ElarisApplication::send_extensions(ElarisLadybirdView& handle) {
    if (!extension_eligible(&handle))
        return;
    handle.extensions_dirty = false;
    emit(&handle, ELARIS_LADYBIRD_EXTENSION);
    for (auto const& extension : extension_registry().extensions()) {
        if (!extension->is_loaded() || !extension->may_run_in(handle.view->is_private()))
            continue;
        auto state = extension->action_state(handle.view->view_id());
        auto name = extension->name().to_byte_string();
        auto extension_id = ByteString::formatted("{}", extension->id());
        auto serial = extension->load_serial();
        if (state.has_value() && state->icon_serial && state->icon_width <= 256 && state->icon_height <= 256 &&
            state->icon_rgba.size() == state->icon_width * state->icon_height * 4) {
            auto bitmap =
                Gfx::Bitmap::create(Gfx::BitmapFormat::RGBA8888, Gfx::AlphaType::Unpremultiplied,
                                    {static_cast<int>(state->icon_width), static_cast<int>(state->icon_height)});
            if (!bitmap.is_error()) {
                for (u32 y = 0; y < state->icon_height; ++y)
                    memcpy(bitmap.value()->scanline_u8(y), state->icon_rgba.offset_pointer(y * state->icon_width * 4),
                           state->icon_width * 4);
                emit_bitmap(&handle, ELARIS_LADYBIRD_EXTENSION, bitmap.value().ptr(), serial, name.characters(),
                            state->enabled, extension_id.characters());
                continue;
            }
        }
        auto icon = extension_icons.icon_of(*extension);
        emit_bitmap(&handle, ELARIS_LADYBIRD_EXTENSION, icon.has_value() ? icon->bitmap() : nullptr, serial,
                    name.characters(),
                    state.has_value() ? state->enabled
                                      : extension->options_url().has_value() ||
                                            can_toggle_extension_sidebar(*extension, handle.view->view_id()),
                    extension_id.characters());
    }
}

void ElarisApplication::publish_extension_icons() {
    for (auto const& extension : extension_registry().extensions()) {
        auto serial = extension->load_serial();
        if (!extension->is_loaded() || published_icons.contains_slow(serial))
            continue;
        auto icon = extension_icons.icon_of(*extension);
        if (!icon.has_value() || !icon->bitmap())
            continue;
        auto id = ByteString::formatted("{}", extension->id());
        emit_bitmap_to(*host, 0, ELARIS_LADYBIRD_EXTENSION, icon->bitmap(), serial, "", 0, id.characters());
        published_icons.append(serial);
    }
}

void ElarisApplication::publish_extension_bindings() {
    if (!reports_extension_bindings || !host->callback || !has_extension_registry())
        return;
    auto keys = extension_registry().shortcuts();
    auto as_array = [](Vector<String> const& keys) {
        AK::JsonArray array;
        for (auto const& key : keys)
            array.must_append(key);
        return array;
    };
    AK::JsonObject bindings;
    bindings.set("normal"sv, as_array(keys.normal));
    bindings.set("private"sv, as_array(keys.private_windows));
    auto const& configured = settings().new_tab_page_url();
    auto url = extension_registry().new_tab_page_url(WebView::IsPrivate::No, configured);
    if (url != configured)
        bindings.set("new_tab"sv, url.serialize());
    auto json = bindings.serialized().to_byte_string();
    ElarisLadybirdEvent event{};
    event.kind = ELARIS_LADYBIRD_EXTENSION_BINDINGS;
    event.text = json.characters();
    host->callback(host->context, &event);
}

extern "C" void elaris_ladybird_watch_extension_windows(ElarisLadybird* bridge) {
    if (!bridge || !on_owner_thread(bridge) || !bridge->callback || !s_application || s_application->host != bridge)
        return;
    s_application->reports_extension_windows = true;
    WebView::ExtensionTabs::set_ui_window_request_handler([bridge](WebView::WindowRequest const& request) {
        AK::JsonObject data;
        auto window = request.window_key;
        auto tab_id = [&](u64 view_id) -> u64 {
            for (auto* handle : bridge->views) {
                if (!extension_eligible(handle) || handle->view->view_id() != view_id)
                    continue;
                if (!window) {
                    if (auto id = WebView::ExtensionTabs::window_id_of(*handle->view); id.has_value())
                        window = WebView::ExtensionTabs::window_key_of(*id).value_or(0);
                }
                return handle->id;
            }
            return 0;
        };
        if (request.view_id.has_value())
            data.set("tab"sv, tab_id(*request.view_id));
        AK::JsonArray moves;
        for (auto const& step : request.moves) {
            AK::JsonArray entry;
            entry.must_append(tab_id(step.view_id));
            entry.must_append(step.window_key);
            entry.must_append(step.index);
            moves.must_append(AK::move(entry));
        }
        data.set("moves"sv, AK::move(moves));
        data.set("window"sv, window);
        using Kind = WebView::WindowRequest::Kind;
        switch (request.kind) {
        case Kind::MoveTabs:
            data.set("kind"sv, "MoveTabs"sv);
            break;
        case Kind::ActivateTab:
            data.set("kind"sv, "ActivateTab"sv);
            break;
        case Kind::SetTabPinned:
            data.set("kind"sv, "SetTabPinned"sv);
            break;
        case Kind::OpenWindow:
            data.set("kind"sv, "OpenWindow"sv);
            break;
        case Kind::ChangeWindow:
            data.set("kind"sv, "ChangeWindow"sv);
            break;
        case Kind::RemoveWindow:
            data.set("kind"sv, "RemoveWindow"sv);
            break;
        }
        data.set("private"sv, request.is_private);
        data.set("popup"sv, request.is_popup);
        data.set("pinned"sv, request.pinned);
        data.set("attention"sv, request.draw_attention);
        if (request.focused.has_value())
            data.set("focused"sv, *request.focused);
        if (request.state.has_value())
            data.set("state"sv, to_underlying(*request.state));
        if (request.left.has_value())
            data.set("left"sv, *request.left);
        if (request.top.has_value())
            data.set("top"sv, *request.top);
        if (request.width.has_value())
            data.set("width"sv, *request.width);
        if (request.height.has_value())
            data.set("height"sv, *request.height);
        AK::JsonArray urls;
        for (auto const& url : request.urls)
            urls.must_append(url.serialize());
        data.set("urls"sv, AK::move(urls));
        auto json = data.serialized().to_byte_string();
        ElarisLadybirdEvent event{};
        event.kind = ELARIS_LADYBIRD_EXTENSION_WINDOW_REQUEST;
        event.request_id = request.id;
        event.text = json.characters();
        bridge->callback(bridge->context, &event);
    });
}

extern "C" int32_t elaris_ladybird_report_window(ElarisLadybird* bridge, uint64_t key, uint64_t const* tabs,
                                                 size_t count, size_t pinned, int32_t current, int32_t const bounds[4],
                                                 uint8_t state, uint8_t popup, uint8_t focused, uint8_t closing,
                                                 uint8_t is_private, uint64_t moved) {
    if (!bridge || !on_owner_thread(bridge) || !key || (count && !tabs) || !bounds ||
        state > to_underlying(WebView::WindowState::Fullscreen) || count > WebView::WindowReport::max_view_count)
        return fail("invalid extension window report");
    WebView::WindowReport report;
    report.window_key = key;
    report.is_popup = popup;
    report.is_focused = focused;
    report.is_closing = closing;
    report.is_private = is_private;
    report.state = static_cast<WebView::WindowState>(state);
    report.bounds = {bounds[0], bounds[1], bounds[2], bounds[3]};
    if (current >= 0 && static_cast<size_t>(current) < count)
        report.current_index = current;
    AK::HashMap<u64, ElarisLadybirdView*> views;
    for (auto* handle : bridge->views) {
        if (extension_eligible(handle) && (handle->view->is_private() == WebView::IsPrivate::Yes) == is_private)
            views.set(handle->id, handle);
    }
    for (size_t i = 0; i < count; ++i) {
        auto* handle = views.get(tabs[i]).value_or(nullptr);
        if (!handle) {
            report.view_ids.append(Optional<u64>{});
            continue;
        }
        auto& view = *handle->view;
        if (view.is_pinned() != (i < pinned))
            view.set_pinned(i < pinned);
        report.view_ids.append(view.view_id());
        if (tabs[i] == moved)
            report.moved_view_id = view.view_id();
    }
    return WebView::ExtensionTabs::window_did_report(report) ? 0 : fail("extension window report rejected");
}

extern "C" void elaris_ladybird_window_request_done(ElarisLadybird* bridge, uint64_t request, char const* error,
                                                    uint64_t new_window) {
    if (!bridge || !on_owner_thread(bridge))
        return;
    Optional<String> message;
    if (error)
        message = String::from_utf8_with_replacement_character(StringView{error, strlen(error)});
    WebView::ExtensionTabs::window_request_done(request, AK::move(message),
                                                new_window ? Optional<u64>{new_window} : Optional<u64>{});
}

extern "C" void elaris_ladybird_watch_extension_bindings(ElarisLadybird* bridge) {
    if (bridge && on_owner_thread(bridge) && s_application && s_application->host == bridge) {
        s_application->reports_extension_bindings = true;
        s_application->publish_extension_bindings();
    }
}

extern "C" int32_t elaris_ladybird_extension_command(ElarisLadybirdView* handle, char const* shortcut) {
    if (!handle || !on_owner_thread(handle->bridge) || !shortcut || !extension_session(*handle))
        return fail("invalid extension shortcut");
    WebView::ExtensionActions::dispatch_command(*handle->view, StringView{shortcut, strlen(shortcut)});
    return succeed();
}

void ElarisApplication::extensions_did_change() {
    if (!host)
        return;
    publish_extension_bindings();
    Vector<u64> loads;
    for (auto const& extension : extension_registry().extensions())
        if (extension->is_loaded())
            loads.append(extension->load_serial());
    extension_icons.keep_only(loads);
    if (published_icons.remove_all_matching([&](u64 serial) { return !loads.contains_slow(serial); })) {
        published_icons.clear();
        emit_bitmap_to(*host, 0, ELARIS_LADYBIRD_EXTENSION, nullptr, 0, "", 0, nullptr);
    }
    publish_extension_icons();
    permission_cache.clear();
    for (auto* handle : host->views) {
        if (!extension_eligible(handle))
            continue;
        if (handle->view->is_current_tab_of_window())
            send_extensions(*handle);
        else
            handle->extensions_dirty = true;
    }
}

ElarisLadybirdView* ElarisApplication::extension_target() const {
    if (!host)
        return nullptr;
    auto ordinary = [](auto* handle) {
        return extension_eligible(handle) && handle->view->is_private() == WebView::IsPrivate::No;
    };
    if (ordinary(host->focused_view))
        return host->focused_view;
    if (ordinary(host->last_active_extension_view))
        return host->last_active_extension_view;
    for (auto* handle : host->views)
        if (ordinary(handle))
            return handle;
    return nullptr;
}

// Permission requests and notices belong to the page the user is on. An install is answered only by the extensions
// page, through elaris_ladybird_manage_extensions(), so a page of the web can never raise one.
void ElarisApplication::prompt_extension(ElarisExtensionPrompt kind, u64 request, String const& message) {
    extension_prompts.push_back({kind, request, message});
    show_next_extension_prompt();
}

void ElarisApplication::show_next_extension_prompt() {
    while (!extension_prompts.empty()) {
        auto* handle = extension_target();
        if (handle && handle->extension_prompt)
            return;
        auto prompt = AK::move(extension_prompts.front());
        extension_prompts.pop_front();
        if (!handle) {
            if (prompt.kind == ELARIS_EXTENSION_PERMISSION)
                answer_extension_permission_prompt(prompt.request, false);
            continue;
        }
        handle->extension_prompt = prompt.kind;
        handle->extension_request = prompt.request;
        handle->extension_token = ++host->next_request;
        emit(handle, ELARIS_LADYBIRD_EXTENSION_PROMPT, prompt.message.to_byte_string().characters(), prompt.kind,
             handle->extension_token);
        return;
    }
}

void ElarisApplication::clear_extension_prompts() {
    while (!extension_prompts.empty()) {
        auto prompt = AK::move(extension_prompts.front());
        extension_prompts.pop_front();
        if (prompt.kind == ELARIS_EXTENSION_PERMISSION)
            answer_extension_permission_prompt(prompt.request, false);
    }
}

static void append_permissions(StringBuilder& text, Vector<WebView::ExtensionPermissionGroup> const& groups) {
    for (auto const& group : groups) {
        text.appendff("\n\n{}", group.heading);
        for (auto const& line : group.lines)
            text.appendff("\n• {}", line);
    }
}

void ElarisApplication::show_extension_install_prompt(WebView::ExtensionInstallPrompt const& prompt) {
    StringBuilder text;
    text.appendff("{}\n{}\n\n{}", prompt.title, prompt.version_line, prompt.intro);
    append_permissions(text, prompt.groups);
    if (prompt.kept_intro.has_value())
        text.appendff("\n\n{}", *prompt.kept_intro);
    append_permissions(text, prompt.kept_groups);
    text.appendff("\n\n{}", prompt.notice);
    if (!manager_prompt) {
        answer_extension_install(prompt.request_id, false);
        return;
    }
    *manager_prompt = {true, prompt.request_id, text.to_string_without_validation(), true};
}

void ElarisApplication::show_extension_permission_prompt(WebView::ExtensionPermissionPrompt const& prompt) {
    StringBuilder text;
    text.appendff("{}\n\n{}", prompt.title, prompt.intro);
    append_permissions(text, prompt.groups);
    prompt_extension(ELARIS_EXTENSION_PERMISSION, prompt.request_id, text.to_string_without_validation());
}

void ElarisApplication::close_extension_permission_prompt(u64 request) {
    std::erase_if(extension_prompts, [request](auto const& prompt) {
        return prompt.kind == ELARIS_EXTENSION_PERMISSION && prompt.request == request;
    });
    if (!host)
        return;
    for (auto* handle : host->views) {
        if (handle->extension_prompt == ELARIS_EXTENSION_PERMISSION && handle->extension_request == request) {
            handle->extension_prompt = ELARIS_EXTENSION_CLOSED;
            emit(handle, ELARIS_LADYBIRD_EXTENSION_PROMPT, {}, 0, handle->extension_token);
            show_next_extension_prompt();
            return;
        }
    }
}

void ElarisApplication::show_extension_notice(String const& title, String const& text) {
    auto message = MUST(String::formatted("{}\n\n{}", title, text));
    if (!manager_prompt) {
        prompt_extension(ELARIS_EXTENSION_NOTICE, 0, message);
        return;
    }
    // The first thing that went wrong is the cause of what follows it.
    if (!manager_prompt->active)
        *manager_prompt = {false, 0, message, true};
}

static void send_extension_size(ElarisLadybirdView& child, Gfx::IntSize size) {
    if (child.id)
        emit(&child, child.extension_ready ? ELARIS_LADYBIRD_EXTENSION_SIZE : ELARIS_LADYBIRD_EXTENSION_MEASURE, {},
             size.width(), size.height());
}

class ElarisExtensionPopup final : public WebView::ExtensionPopup {
  public:
    ElarisExtensionPopup(ElarisLadybirdView& child, u64 owner, String id)
        : ExtensionPopup(owner, AK::move(id)), m_child(child) {
        child.extension_owner = owner;
        attach_to_view();
    }
    ~ElarisExtensionPopup() override {
        m_child.extension_owner.clear();
        m_child.popup_closed = true;
        emit(&m_child, ELARIS_LADYBIRD_POPUP_CLOSED);
    }
    WebView::ViewImplementation& view() override {
        return *m_child.view;
    }
    void did_resize(Gfx::IntSize size) override {
        send_extension_size(m_child, size);
    }
    void did_become_ready_to_show() override {
        m_child.extension_ready = true;
        send_extension_size(m_child, size());
    }

  private:
    ElarisLadybirdView& m_child;
};

AK::OwnPtr<WebView::ExtensionPopup> ElarisApplication::create_extension_popup(WebView::ViewImplementation& owner,
                                                                              String id) {
    if (!host || !host->callback)
        return {};
    auto extension = extension_registry().find_by_id(id);
    if (!extension || !extension->may_run_in(owner.is_private()))
        return {};
    for (auto* handle : host->views) {
        if (handle->view.ptr() != &owner || !handle->id || !extension_session(*handle))
            continue;
        ElarisLadybirdView* child{};
        if (create_view(host, 0, owner.session(), &child, nullptr, &owner) != 0)
            return {};
        child->popup_source = handle;
        child->popup_request = ++host->next_request;
        emit(handle, ELARIS_LADYBIRD_POPUP, extension->name().to_byte_string().characters(), 2, child->popup_request);
        return AK::make<ElarisExtensionPopup>(*child, owner.view_id(), AK::move(id));
    }
    return {};
}

extern "C" int32_t elaris_ladybird_extension(ElarisLadybirdView* handle, int32_t action, uint64_t token) {
    if (!handle || !on_owner_thread(handle->bridge) || !extension_session(*handle))
        return fail("invalid extension session");
    if (handle->view->is_private() == WebView::IsPrivate::Yes && action != ELARIS_EXTENSION_CLICK)
        return fail("cannot manage extensions in private windows");
    auto& app = *s_application;
    if (action == ELARIS_EXTENSION_CLICK || action == ELARIS_EXTENSION_REMOVE) {
        for (auto const& extension : app.extension_registry().extensions()) {
            if (!extension->is_loaded() || extension->load_serial() != token)
                continue;
            if (!extension->may_run_in(handle->view->is_private()))
                return fail("extension not allowed in private windows");
            auto id = extension->id();
            if (action == ELARIS_EXTENSION_REMOVE) {
                app.remove_installed_extension(id);
                return succeed();
            }
            if (extension_eligible(handle))
                handle->bridge->last_active_extension_view = handle;
            auto& tab = *handle->view;
            auto result = extension->action_state(tab.view_id()).has_value() ? WebView::ExtensionActions::click(tab, id)
                          : app.can_toggle_extension_sidebar(*extension, tab.view_id())
                              ? WebView::ExtensionActions::toggle_sidebar(tab, id)
                              : WebView::ExtensionActions::open_options_page(tab, id);
            if (result.is_error())
                app.show_extension_notice(extension->name(), result.error());
            return succeed();
        }
        return succeed();
    }
    if (!handle->extension_prompt || token != handle->extension_token)
        return succeed();
    auto kind = std::exchange(handle->extension_prompt, ELARIS_EXTENSION_CLOSED);
    auto request = handle->extension_request;
    if (kind == ELARIS_EXTENSION_PERMISSION)
        app.answer_extension_permission_prompt(request, action == ELARIS_EXTENSION_ACCEPT);
    app.show_next_extension_prompt();
    return succeed();
}

static RefPtr<WebView::Extension> extension_with_options_page(StringView id) {
    for (auto const& extension : WebView::Application::extension_registry().extensions())
        if (extension->is_loaded() && extension->id() == id && extension->options_url().has_value())
            return extension;
    return {};
}

AK::JsonArray ElarisApplication::installed_extensions_json() {
    publish_extension_icons();
    auto previous = AK::move(permission_cache);
    AK::JsonArray extensions;
    auto& registry = WebView::Application::extension_registry();
    for (auto const& extension : registry.installed()) {
        AK::JsonObject object;
        object.set("id"sv, extension.id);
        object.set("name"sv, extension.name);
        object.set("version"sv, extension.version);
        object.set("enabled"sv, extension.enabled);
        object.set("private_browsing_allowed"sv, extension.private_browsing_allowed);
        object.set("private_browsing_refused"sv, extension.private_browsing_refused);
        object.set("loaded"sv, extension.is_loaded);
        object.set("can_review"sv, extension.can_review);
        if (extension.load_error.has_value())
            object.set("load_error"sv, *extension.load_error);
        object.set("update_pending"sv, extension.is_update_pending);
        object.set("removal_pending"sv, extension.removed || extension.is_removal_pending);
        object.set("has_options"sv, extension_with_options_page(extension.id) != nullptr);
        // The page shows what the extension may do as the engine words it. An extension whose package can't be read
        // lists none, and the page says so.
        auto cached = previous.take(extension.id);
        if (!cached.has_value() || cached->version != extension.version ||
            cached->update_pending != extension.is_update_pending) {
            cached = CachedPermissions{extension.version, extension.is_update_pending, {}};
            auto groups = registry.installed_permissions(extension.id);
            if (groups.is_error())
                warnln("Could not read the permissions of the extension {}: {}", extension.id, groups.error());
            else
                cached->groups = groups.release_value();
        }
        if (cached->groups.has_value()) {
            AK::JsonArray permissions;
            for (auto const& group : *cached->groups) {
                AK::JsonObject entry;
                entry.set("heading"sv, group.heading);
                AK::JsonArray lines;
                for (auto const& line : group.lines)
                    lines.must_append(line);
                entry.set("lines"sv, AK::move(lines));
                permissions.must_append(AK::move(entry));
            }
            object.set("permissions"sv, AK::move(permissions));
            permission_cache.set(extension.id, cached.release_value());
        }
        extensions.must_append(AK::move(object));
    }
    return extensions;
}

extern "C" int32_t elaris_ladybird_manage_extensions(ElarisLadybird* bridge, int32_t action, char const* argument,
                                                     uint64_t request, char** out_json) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !out_json)
        return fail("managing extensions requires the bridge owner thread");
    auto& app = *s_application;
    StringView target = argument ? StringView(argument, strlen(argument)) : StringView{};
    ElarisApplication::ManagerPrompt prompt;
    app.manager_prompt = &prompt;
    switch (action) {
    case ELARIS_EXTENSION_LIST:
        break;
    case ELARIS_EXTENSION_ENABLE:
    case ELARIS_EXTENSION_DISABLE:
        app.set_installed_extension_enabled(target, action == ELARIS_EXTENSION_ENABLE);
        break;
    case ELARIS_EXTENSION_ALLOW_PRIVATE:
    case ELARIS_EXTENSION_DENY_PRIVATE:
        (void)app.set_installed_extension_private_browsing_allowed(target, action == ELARIS_EXTENSION_ALLOW_PRIVATE);
        break;
    case ELARIS_EXTENSION_UNINSTALL:
        app.permission_cache.clear();
        app.remove_installed_extension(target);
        break;
    case ELARIS_EXTENSION_OPTIONS: {
        auto extension = extension_with_options_page(target);
        // The tab for the options page opens from a page of the same session, as an extension's own call does.
        auto* opener = app.extension_target();
        if (!extension || !opener) {
            app.show_extension_notice(extension ? extension->name() : "Extension"_string,
                                      extension ? "Open a website, then try again."_string
                                                : "This extension has no options page."_string);
            break;
        }
        if (auto result = WebView::ExtensionActions::open_options_page(*opener->view, extension->id());
            result.is_error())
            app.show_extension_notice(extension->name(), result.error());
        break;
    }
    case ELARIS_EXTENSION_INSTALL:
        app.begin_extension_install(target);
        break;
    case ELARIS_EXTENSION_REVIEW:
        app.begin_extension_install(target, WebView::Application::ExtensionInstallSource::Installed);
        break;
    case ELARIS_EXTENSION_ANSWER_ACCEPT:
    case ELARIS_EXTENSION_ANSWER_DECLINE:
        if (action == ELARIS_EXTENSION_ANSWER_ACCEPT)
            app.permission_cache.clear();
        app.answer_extension_install(request, action == ELARIS_EXTENSION_ANSWER_ACCEPT);
        break;
    default:
        app.manager_prompt = nullptr;
        return fail("unknown extension action");
    }
    app.manager_prompt = nullptr;
    AK::JsonObject result;
    result.set("extensions"sv, app.installed_extensions_json());
    if (prompt.active) {
        AK::JsonObject entry;
        entry.set("kind"sv, prompt.install ? "install"sv : "notice"sv);
        entry.set("request"sv, prompt.request);
        entry.set("message"sv, prompt.message);
        result.set("prompt"sv, AK::move(entry));
    }
    *out_json = strdup(result.serialized().to_byte_string().characters());
    return *out_json ? succeed() : fail("out of memory");
}
