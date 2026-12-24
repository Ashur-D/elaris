Optional<WebView::ViewImplementation&> ElarisApplication::open_blank_new_tab(Web::HTML::ActivateTab activate_tab,
                                                                             WebView::ViewImplementation const* related,
                                                                             MayBePrivate may_be_private) const {
    if (!related && may_be_private == MayBePrivate::No) {
        if (auto* target = extension_target())
            related = target->view.ptr();
    }
    if (!host || !host->callback || !related ||
        (may_be_private == MayBePrivate::No && related->is_private() == WebView::IsPrivate::Yes))
        return {};
    auto source = std::find_if(host->views.begin(), host->views.end(), [&](auto const* candidate) {
        return candidate->view.ptr() == related && (candidate->source_requested || extension_session(*candidate));
    });
    if (source == host->views.end() || !(*source)->id)
        return {};
    auto* handle = *source;
    bool from_source = std::exchange(handle->source_requested, false);
    ElarisLadybirdView* child{};
    if (create_view(host, 0, handle->view->session(), &child) != 0)
        return {};
    if (!from_source && activate_tab == Web::HTML::ActivateTab::Yes)
        child->view->set_system_visibility_state(Web::HTML::VisibilityState::Hidden);
    child->popup_source = handle;
    child->popup_request = ++handle->bridge->next_request;
    ElarisLadybirdEvent event{};
    event.kind = ELARIS_LADYBIRD_SOURCE_TAB;
    event.view_id = handle->id;
    event.request_id = child->popup_request;
    event.value = (from_source || activate_tab == Web::HTML::ActivateTab::Yes) ? 1 : 0;
    host->callback(host->context, &event);
    return *child->view;
}

extern "C" int32_t elaris_ladybird_adopt_popup(ElarisLadybird* bridge, uint64_t source, uint64_t request_id,
                                               uint64_t id, ElarisLadybirdView** out_view) {
    if (!bridge || !on_owner_thread(bridge) || !out_view || !id)
        return fail("invalid popup adoption");
    *out_view = nullptr;
    auto entry = std::find_if(bridge->views.begin(), bridge->views.end(), [&](auto const* candidate) {
        return candidate->popup_source && candidate->popup_source->id == source &&
               candidate->popup_request == request_id;
    });
    if (entry == bridge->views.end())
        return succeed();
    auto* popup = *entry;
    auto& session = popup->view->session();
    bool expired = session.retired() || &session != &popup->popup_source->view->session();
    expired = expired || bridge->clearing.contains(session.id());
    if (expired || popup->popup_closed) {
        elaris_ladybird_destroy_view(popup);
        return succeed();
    }
    popup->popup_source = nullptr;
    popup->id = id;
    if (popup->activate_on_adoption)
        emit(popup, ELARIS_LADYBIRD_ACTIVATE);
    popup->view->set_system_visibility_state(Web::HTML::VisibilityState::Visible);
    s_application->send_extensions(*popup);
    if (popup->extension_owner.has_value()) {
        if (auto* panel = s_application->extension_popup_of_tab(*popup->extension_owner)) {
            auto size = panel->size();
            if (popup->extension_ready || size != WebView::ExtensionPopup::minimum_size)
                send_extension_size(*popup, size);
        }
    }
    auto& view = *popup->view;
    emit(popup, ELARIS_LADYBIRD_NAVIGATION_COMMITTED, to_utf8(view.url()));
    emit(popup, ELARIS_LADYBIRD_TITLE, to_utf8(view.title()));
    emit(popup, ELARIS_LADYBIRD_LOADING, {}, view.is_loading());
    emit(popup, ELARIS_LADYBIRD_FRAME);
    emit_permission_prompt(*popup);
    for (auto const& [indicator, key] : {std::pair{WebView::TabIndicator::UsingLocation, "location"},
                                         std::pair{WebView::TabIndicator::UsingMicrophone, "microphone"}})
        emit(popup, ELARIS_LADYBIRD_PERMISSION_USE, key, view.tab_indicator_visible(indicator));
    if (popup->web_fullscreen)
        emit(popup, ELARIS_LADYBIRD_WEB_FULLSCREEN, {}, 1);
    *out_view = popup;
    return succeed();
}

extern "C" int32_t elaris_ladybird_adopt_extension_sidebar(ElarisLadybird* bridge, uint64_t source, uint64_t request_id,
                                                           uint64_t id, ElarisLadybirdView** out_view) {
    if (!bridge || !on_owner_thread(bridge) || !out_view || !id)
        return fail("invalid extension sidebar adoption");
    *out_view = nullptr;
    auto entry = std::find_if(bridge->views.begin(), bridge->views.end(), [&](auto* candidate) {
        return candidate->sidebar_source && candidate->sidebar_source->id == source &&
               candidate->sidebar_request == request_id;
    });
    if (entry == bridge->views.end())
        return succeed();
    auto* sidebar = *entry;
    auto& session = sidebar->view->session();
    bool expired =
        session.retired() || !sidebar->sidebar_source || &session != &sidebar->sidebar_source->view->session();
    expired = expired || bridge->clearing.contains(session.id());
    if (expired || sidebar->sidebar_closing) {
        elaris_ladybird_destroy_view(sidebar);
        return succeed();
    }
    sidebar->sidebar_source = nullptr;
    sidebar->id = id;
    auto& view = *sidebar->view;
    emit(sidebar, ELARIS_LADYBIRD_NAVIGATION_COMMITTED, to_utf8(view.url()));
    emit(sidebar, ELARIS_LADYBIRD_TITLE, to_utf8(view.title()));
    emit(sidebar, ELARIS_LADYBIRD_LOADING, {}, view.is_loading() ? 1 : 0);
    emit(sidebar, ELARIS_LADYBIRD_FRAME);
    *out_view = sidebar;
    return succeed();
}

extern "C" int32_t elaris_ladybird_create_view(ElarisLadybird* bridge, uint64_t view_id,
                                               ElarisLadybirdView** out_view) {
    if (!bridge || !on_owner_thread(bridge) || !s_application)
        return fail("view creation requires a live engine on the owner thread");
    return create_view(bridge, view_id, WebView::Application::default_session(), out_view);
}

class ElarisExtensionSidebar final : public WebView::ExtensionSidebar {
  public:
    AK_ALLOC_WITH_KMALLOC;

    ElarisExtensionSidebar(ElarisLadybirdView& handle, String id) : ExtensionSidebar(AK::move(id)), m_handle(handle) {}

    ~ElarisExtensionSidebar() override {
        m_handle.view->detach_sidebar();
        if (m_handle.sidebar_closing)
            return;
        m_handle.sidebar_closing = true;
        if (m_handle.id)
            emit(&m_handle, ELARIS_LADYBIRD_EXTENSION_SIDEBAR_CLOSED);
        else
            elaris_ladybird_destroy_view(&m_handle);
    }

    WebView::ViewImplementation& view() override {
        return *m_handle.view;
    }

  private:
    void set_view_visible(bool visible) override {
        m_handle.view->set_system_visibility_state(visible ? Web::HTML::VisibilityState::Visible
                                                           : Web::HTML::VisibilityState::Hidden);
        emit(&m_handle, ELARIS_LADYBIRD_EXTENSION_SIDEBAR_VISIBILITY, {}, visible ? 1 : 0);
    }

    ElarisLadybirdView& m_handle;
};

AK::OwnPtr<WebView::ExtensionSidebar> ElarisApplication::create_extension_sidebar(WebView::ViewImplementation& tab,
                                                                                  u64 window_id, String extension_id) {
    if (!host || !host->callback)
        return {};
    auto source = std::find_if(host->views.begin(), host->views.end(),
                               [&](auto* candidate) { return candidate->view.ptr() == &tab && candidate->id; });
    if (source == host->views.end() || !tab.session().extensions_enabled())
        return {};
    auto* opener = *source;
    ElarisLadybirdView* handle{};
    if (create_view(host, 0, tab.session(), &handle, nullptr, nullptr, window_id) != 0 || !handle)
        return {};
    handle->sidebar_source = opener;
    handle->sidebar_request = ++host->next_request;
    auto extension = extension_registry().find_by_id(extension_id);
    emit(opener, ELARIS_LADYBIRD_EXTENSION_SIDEBAR_OPEN,
         (extension ? extension->name() : extension_id).to_byte_string().characters(), 0, handle->sidebar_request);
    return AK::make<ElarisExtensionSidebar>(*handle, AK::move(extension_id));
}
