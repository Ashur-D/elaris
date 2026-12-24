static Optional<Web::HTML::AutoplayPolicy> autoplay_policy(Optional<i32> value) {
    switch (value.value_or(-1)) {
    case 0:
        return Web::HTML::AutoplayPolicy::AllowAudioAndVideo;
    case 1:
        return Web::HTML::AutoplayPolicy::BlockAudio;
    case 2:
        return Web::HTML::AutoplayPolicy::BlockAudioAndVideo;
    default:
        return {};
    }
}

struct ParsedAutoplay {
    Web::HTML::AutoplayPolicy policy;
    OrderedHashMap<String, Web::HTML::AutoplayPolicy> sites;
};

static Optional<ParsedAutoplay> parse_autoplay_settings(int32_t default_policy, char const* json) {
    auto policy = autoplay_policy(default_policy);
    auto rows = JsonValue::from_string(AK::StringView{json, strlen(json)});
    if (!policy.has_value() || rows.is_error() || !rows.value().is_array())
        return {};
    OrderedHashMap<String, Web::HTML::AutoplayPolicy> sites;
    for (auto const& row : rows.value().as_array().values()) {
        if (!row.is_array() || row.as_array().size() != 2 || !row.as_array().at(0).is_string())
            return {};
        auto site_policy = autoplay_policy(row.as_array().at(1).get_i32());
        if (!site_policy.has_value())
            return {};
        sites.set(row.as_array().at(0).as_string(), *site_policy);
    }
    return ParsedAutoplay{*policy, AK::move(sites)};
}

extern "C" int32_t elaris_ladybird_set_autoplay(ElarisLadybird* bridge, int32_t default_policy, char const* json) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !json)
        return fail("autoplay settings require the bridge owner thread");
    auto parsed = parse_autoplay_settings(default_policy, json);
    if (!parsed.has_value())
        return fail("invalid autoplay settings");
    auto& settings = WebView::Application::settings();
    settings.remove_all_autoplay_site_filters();
    for (auto const& [site, site_policy] : parsed->sites)
        settings.add_autoplay_site_filter(site, site_policy);
    settings.set_autoplay_policy(parsed->policy);
    return succeed();
}

static Optional<AK::HashMap<AK::String, bool>> parse_force_dark_overrides(char const* json) {
    if (!json)
        return {};
    auto rows = JsonValue::from_string(AK::StringView{json, strlen(json)});
    if (rows.is_error() || !rows.value().is_array())
        return {};
    AK::HashMap<AK::String, bool> overrides;
    for (auto const& row : rows.value().as_array().values()) {
        if (!row.is_array() || row.as_array().size() != 2 || !row.as_array().at(0).is_string() ||
            !row.as_array().at(1).is_bool() || row.as_array().at(0).as_string().is_empty())
            return {};
        overrides.set(row.as_array().at(0).as_string(), row.as_array().at(1).as_bool());
    }
    return overrides;
}

extern "C" int32_t elaris_ladybird_set_force_dark(ElarisLadybird* bridge, int32_t enabled, char const* json) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !json)
        return fail("force dark requires the bridge owner thread");
    auto overrides = parse_force_dark_overrides(json);
    if (!overrides.has_value())
        return fail("invalid force-dark site overrides");
    auto& settings = WebView::Application::settings();
    auto content_settings = settings.content_settings();
    auto next_overrides = overrides.release_value();
    bool changed = content_settings.enable_force_dark != (enabled != 0) ||
                   content_settings.force_dark_per_host.size() != next_overrides.size();
    for (auto const& [host, value] : next_overrides) {
        if (content_settings.force_dark_per_host.get(host) != value)
            changed = true;
    }
    if (changed) {
        content_settings.enable_force_dark = enabled != 0;
        content_settings.force_dark_per_host = move(next_overrides);
        settings.set_content_settings(move(content_settings));
    }
    return succeed();
}

extern "C" int32_t elaris_ladybird_set_private_force_dark(ElarisLadybird* bridge, int32_t enabled, char const* json) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !json)
        return fail("private force dark requires the bridge owner thread");
    auto overrides = parse_force_dark_overrides(json);
    if (!overrides.has_value())
        return fail("invalid private force-dark site overrides");
    bridge->private_force_dark_overrides = overrides.release_value();
    for (auto* handle : bridge->views) {
        if (handle->view->is_private() == WebView::IsPrivate::Yes)
            handle->view->set_private_force_dark_settings(enabled != 0, bridge->private_force_dark_overrides);
    }
    return succeed();
}

extern "C" int32_t elaris_ladybird_set_content_blocking(ElarisLadybird* bridge, int32_t enabled, char const* json) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !json)
        return fail("content blocking requires the bridge owner thread");
    auto rows = JsonValue::from_string(AK::StringView{json, strlen(json)});
    if (rows.is_error() || !rows.value().is_array())
        return fail("invalid content blocker lists");
    HashTable<String> selected;
    for (auto const& row : rows.value().as_array().values()) {
        if (!row.is_string())
            return fail("invalid content blocker list identifier");
        selected.set(row.as_string());
    }

    auto& settings = WebView::Application::settings();
    bool enabling_list = false;
    for (auto const& list : Vector<WebView::ContentBlockerList>(settings.content_blocker_lists())) {
        if (!list.built_in)
            continue;
        auto should_enable = selected.contains(list.identifier);
        enabling_list = enabling_list || (should_enable && !list.enabled);
        if (should_enable != list.enabled)
            settings.set_content_blocker_list_enabled(list.identifier, should_enable);
    }

    // Engine downloads lists only when filter list updates turn on, or on its daily check. Turning them off first makes
    // turning them back on fetch the list that was just enabled.
    bool updating = enabled != 0;
    if (updating && enabling_list && settings.filter_list_updates_enabled())
        settings.set_filter_list_updates_enabled(false);
    settings.set_content_blocker_enabled(updating);
    settings.set_filter_list_updates_enabled(updating);
    if (updating) {
        for (auto const& list : Vector<WebView::ContentBlockerList>(settings.content_blocker_lists())) {
            if (list.enabled)
                s_application->request_content_blocker_list_download(list.identifier);
        }
    }
    return succeed();
}

extern "C" int32_t elaris_ladybird_add_content_blocker_subscription(ElarisLadybird* bridge, char const* raw_url) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !raw_url)
        return fail("content blocker subscriptions require the bridge owner thread");
    auto url_string = String::from_utf8(StringView{raw_url, strlen(raw_url)});
    if (url_string.is_error())
        return fail("filter subscription URL is not valid UTF-8");
    auto url = URL::Parser::basic_parse(url_string.value());
    if (!url.has_value() || !url->scheme().is_one_of("http"sv, "https"sv))
        return fail("filter subscriptions must use HTTP or HTTPS");

    auto& settings = WebView::Application::settings();
    for (auto const& list : settings.content_blocker_lists()) {
        if (!list.built_in && list.url == url)
            return succeed();
    }
    auto identifier = settings.add_content_blocker_list(url->serialize(), url);
    s_application->request_content_blocker_list_download(identifier);
    return succeed();
}

extern "C" int32_t elaris_ladybird_content_blocker_lists(ElarisLadybird* bridge, char** out_json) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !out_json)
        return fail("content blocker lists require the bridge owner thread");

    AK::JsonArray lists;
    for (auto const& list : WebView::Application::settings().content_blocker_lists()) {
        if (list.built_in)
            continue;
        AK::JsonObject item;
        item.set("identifier"sv, list.identifier);
        item.set("name"sv, list.name);
        if (list.url.has_value())
            item.set("url"sv, list.url->serialize());
        MUST(lists.append(move(item)));
    }
    *out_json = strdup(lists.serialized().to_byte_string().characters());
    return *out_json ? succeed() : fail("out of memory");
}

extern "C" int32_t elaris_ladybird_remove_content_blocker_list(ElarisLadybird* bridge, char const* raw_identifier) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !raw_identifier)
        return fail("removing a content blocker list requires the bridge owner thread");
    auto identifier = String::from_utf8(StringView{raw_identifier, strlen(raw_identifier)});
    if (identifier.is_error() || identifier.value().is_empty())
        return fail("content blocker list identifier must be valid UTF-8");

    auto& settings = WebView::Application::settings();
    auto list = settings.content_blocker_list(identifier.value());
    if (!list.has_value() || list->built_in)
        return fail("custom content blocker list was not found");
    if (!settings.remove_content_blocker_list(identifier.value()))
        return fail("custom content blocker list could not be removed");

    auto path = LexicalPath::join(WebView::Application::profile().paths().data,
                                  ByteString::formatted("ContentBlocking/Lists/{}.txt", identifier.value()))
                    .string();
    (void)FileSystem::remove(path, FileSystem::RecursionMode::Disallowed);
    return succeed();
}

extern "C" int32_t elaris_ladybird_import_content_blocker_list(ElarisLadybird* bridge, char const* raw_name,
                                                               char const* raw_contents) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !raw_name || !raw_contents)
        return fail("content blocker imports require the bridge owner thread");
    auto name = String::from_utf8(StringView{raw_name, strlen(raw_name)});
    auto contents = String::from_utf8(StringView{raw_contents, strlen(raw_contents)});
    if (name.is_error() || name.value().is_empty() || contents.is_error())
        return fail("filter list name and contents must be valid UTF-8");
    auto result = s_application->import_local_content_blocker_list(name.release_value(), contents.release_value());
    if (result.is_error())
        return fail("Ladybird could not import the filter list");
    return succeed();
}

extern "C" int32_t elaris_ladybird_set_custom_content_blocker_filters(ElarisLadybird* bridge, char const* raw_filters) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !raw_filters)
        return fail("custom content filters require the bridge owner thread");
    auto filters = String::from_utf8(StringView{raw_filters, strlen(raw_filters)});
    if (filters.is_error() || filters.value().bytes().size() > 4 * MiB)
        return fail("custom content filters must be valid UTF-8 and no larger than 4 MiB");
    WebView::Application::settings().set_custom_content_blocker_filters(filters.release_value());
    return succeed();
}
