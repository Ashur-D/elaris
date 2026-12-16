// SPDX-License-Identifier: GPL-3.0-only
// Included after create_view so extension popups can use the same adoption path as web popups.

static bool extension_session(ElarisLadybirdView const& handle) {
    return &handle.view->session() == &WebView::Application::default_session();
}

void ElarisApplication::send_extensions(ElarisLadybirdView& handle) {
    if (!handle.id || !extension_session(handle) || handle.view->is_extension_popup())
        return;
    emit(&handle, ELARIS_LADYBIRD_EXTENSION);
    for (auto const& extension : extension_registry().extensions()) {
        if (!extension->is_loaded())
            continue;
        auto state = extension->action_state(handle.view->view_id());
        auto name = extension->name().to_byte_string();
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
                            state->enabled);
                continue;
            }
        }
        auto icon = extension_icons.icon_of(*extension);
        emit_bitmap(&handle, ELARIS_LADYBIRD_EXTENSION, icon.has_value() ? icon->bitmap() : nullptr, serial,
                    name.characters(), state.has_value() ? state->enabled : extension->options_url().has_value());
    }
}

void ElarisApplication::extensions_did_change() {
    if (!host)
        return;
    Vector<u64> loads;
    for (auto const& extension : extension_registry().extensions())
        if (extension->is_loaded())
            loads.append(extension->load_serial());
    extension_icons.keep_only(loads);
    for (auto* handle : host->views)
        send_extensions(*handle);
}

ElarisLadybirdView* ElarisApplication::extension_target(bool manager) {
    if (!host)
        return nullptr;
    auto eligible = [manager](auto* handle) {
        return handle && handle->id && extension_session(*handle) &&
               (!manager || to_utf8(handle->view->url()) == "about:extensions");
    };
    if (eligible(host->focused_view))
        return host->focused_view;
    for (auto* handle : host->views)
        if (eligible(handle))
            return handle;
    return nullptr;
}

void ElarisApplication::prompt_extension(ElarisExtensionPrompt kind, u64 request, String const& message) {
    auto* handle = extension_target(kind == ELARIS_EXTENSION_PICKER || kind == ELARIS_EXTENSION_INSTALL);
    if (!handle || handle->extension_prompt) {
        if (kind == ELARIS_EXTENSION_INSTALL)
            answer_extension_install(request, false);
        if (kind == ELARIS_EXTENSION_PERMISSION)
            answer_extension_permission_prompt(request, false);
        return;
    }
    handle->extension_prompt = kind;
    handle->extension_request = request;
    handle->extension_token = ++host->next_request;
    emit(handle, ELARIS_LADYBIRD_EXTENSION_PROMPT, message.to_byte_string().characters(), kind,
         handle->extension_token);
}

static void append_permissions(StringBuilder& text, Vector<WebView::ExtensionPermissionGroup> const& groups) {
    for (auto const& group : groups) {
        text.appendff("\n\n{}", group.heading);
        for (auto const& line : group.lines)
            text.appendff("\n• {}", line);
    }
}

void ElarisApplication::choose_extension_to_install() {
    prompt_extension(ELARIS_EXTENSION_PICKER, 0, {});
}

void ElarisApplication::show_extension_install_prompt(WebView::ExtensionInstallPrompt const& prompt) {
    StringBuilder text;
    text.appendff("{}\n{}\n\n{}", prompt.title, prompt.version_line, prompt.intro);
    append_permissions(text, prompt.groups);
    if (prompt.kept_intro.has_value())
        text.appendff("\n\n{}", *prompt.kept_intro);
    append_permissions(text, prompt.kept_groups);
    text.appendff("\n\n{}", prompt.notice);
    prompt_extension(ELARIS_EXTENSION_INSTALL, prompt.request_id, text.to_string_without_validation());
}

void ElarisApplication::show_extension_permission_prompt(WebView::ExtensionPermissionPrompt const& prompt) {
    StringBuilder text;
    text.appendff("{}\n\n{}", prompt.title, prompt.intro);
    append_permissions(text, prompt.groups);
    prompt_extension(ELARIS_EXTENSION_PERMISSION, prompt.request_id, text.to_string_without_validation());
}

void ElarisApplication::close_extension_permission_prompt(u64 request) {
    if (!host)
        return;
    for (auto* handle : host->views) {
        if (handle->extension_prompt == ELARIS_EXTENSION_PERMISSION && handle->extension_request == request) {
            handle->extension_prompt = ELARIS_EXTENSION_CLOSED;
            emit(handle, ELARIS_LADYBIRD_EXTENSION_PROMPT, {}, 0, handle->extension_token);
        }
    }
}

void ElarisApplication::show_extension_notice(String const& title, String const& text) {
    prompt_extension(ELARIS_EXTENSION_NOTICE, 0, MUST(String::formatted("{}\n\n{}", title, text)));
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
        if (m_child.id)
            emit(&m_child, ELARIS_LADYBIRD_EXTENSION_SIZE, {}, size.width(), size.height());
    }

  private:
    ElarisLadybirdView& m_child;
};

AK::OwnPtr<WebView::ExtensionPopup> ElarisApplication::create_extension_popup(WebView::ViewImplementation& owner,
                                                                              String id) {
    if (!host || !host->callback)
        return {};
    for (auto* handle : host->views) {
        if (handle->view.ptr() != &owner || !handle->id || !extension_session(*handle))
            continue;
        ElarisLadybirdView* child{};
        if (create_view(host, 0, owner.session(), &child, nullptr, &owner) != 0)
            return {};
        child->popup_source = handle;
        child->popup_request = ++host->next_request;
        auto extension = extension_registry().find_by_id(id);
        emit(handle, ELARIS_LADYBIRD_POPUP, extension ? extension->name().to_byte_string().characters() : "", 2,
             child->popup_request);
        return AK::make<ElarisExtensionPopup>(*child, owner.view_id(), AK::move(id));
    }
    return {};
}

extern "C" int32_t elaris_ladybird_extension(ElarisLadybirdView* handle, int32_t action, uint64_t token,
                                             char const* path) {
    if (!handle || !on_owner_thread(handle->bridge) || !extension_session(*handle))
        return fail("invalid extension session");
    auto& app = *s_application;
    if (action == ELARIS_EXTENSION_CLICK || action == ELARIS_EXTENSION_REMOVE) {
        for (auto const& extension : app.extension_registry().extensions()) {
            if (!extension->is_loaded() || extension->load_serial() != token)
                continue;
            auto id = extension->id();
            if (action == ELARIS_EXTENSION_REMOVE) {
                app.remove_installed_extension(id);
                return succeed();
            }
            auto& tab = *handle->view;
            auto result = extension->action_state(tab.view_id()).has_value()
                              ? WebView::ExtensionActions::click(tab, id)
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
    if (kind == ELARIS_EXTENSION_PICKER && action == ELARIS_EXTENSION_FILE && path &&
        to_utf8(handle->view->url()) == "about:extensions")
        app.begin_extension_install(StringView(path, strlen(path)));
    else if (kind == ELARIS_EXTENSION_INSTALL)
        app.answer_extension_install(request, action == ELARIS_EXTENSION_ACCEPT);
    else if (kind == ELARIS_EXTENSION_PERMISSION)
        app.answer_extension_permission_prompt(request, action == ELARIS_EXTENSION_ACCEPT);
    return succeed();
}
