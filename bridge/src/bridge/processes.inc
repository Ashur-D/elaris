static String task_manager_site_label(URL::URL const& url) {
    if (url == URL::about_blank())
        return {};
    if (url.host().has_value()) {
        if (auto domain = url.host()->registrable_domain(); domain.has_value())
            return domain.release_value();
        if (auto host = url.serialized_host(); !host.is_empty())
            return MUST(String::from_utf8(host));
    }
    if (url.scheme() == "file"sv && !url.basename().is_empty())
        return MUST(String::from_byte_string(url.basename()));
    return MUST(String::formatted("{}:", url.scheme()));
}

static String task_manager_frame_name(URL::URL const& url) {
    if (url.host().has_value())
        return MUST(String::formatted("{}{}", url.host()->serialize(), url.serialize_path()));
    if (url.scheme() == "data"sv)
        return "data:"_string;
    return MUST(String::from_byte_string(url.serialize_for_display()));
}

static AK::JsonObject process_json(AK::HashMap<u64, uint64_t> const& view_ids,
                                   WebView::ProcessSnapshot const& process) {
    using WebView::ProcessType;
    AK::JsonObject object;
    object.set("id"sv, process.child_id);
    object.set("pid"sv, static_cast<i64>(process.pid));
    object.set("kind"sv, WebView::process_name_from_type(process.type));
    object.set("private"sv, process.is_private == WebView::IsPrivate::Yes);
    object.set("title"sv, process.title.has_value() ? AK::JsonValue{process.title->to_utf8()} : AK::JsonValue{});
    auto has_site =
        first_is_one_of(process.type, ProcessType::WebContent, ProcessType::RequestServer, ProcessType::ImageDecoder);
    object.set("site"sv,
               has_site && process.site_url.has_value() ? task_manager_site_label(*process.site_url) : String{});
    object.set("owner"sv,
               process.owner_child_id.has_value() ? AK::JsonValue{*process.owner_child_id} : AK::JsonValue{});
    object.set("cpu"sv, static_cast<double>(process.cpu_percent));
    object.set("memory"sv, process.memory_usage_bytes);
    object.set("spare"sv, process.type == ProcessType::WebContent && process.title == "(spare)"_utf16);
    AK::JsonArray tabs;
    for (auto const& tab : process.tabs) {
        AK::JsonObject entry;
        entry.set("view"sv, view_ids.get(tab.page.view_id).value_or(0));
        entry.set("title"sv, tab.title.to_utf8());
        MUST(tabs.append(move(entry)));
    }
    object.set("tabs"sv, move(tabs));
    AK::JsonArray frames;
    for (auto const& frame : process.frames) {
        AK::JsonObject entry;
        entry.set("name"sv, task_manager_frame_name(frame.url));
        entry.set("url"sv, MUST(String::from_byte_string(frame.url.serialize_for_display())));
        entry.set("sandboxed"sv, frame.is_sandboxed);
        MUST(frames.append(move(entry)));
    }
    object.set("frames"sv, move(frames));
    return object;
}

extern "C" int32_t elaris_ladybird_processes(ElarisLadybird* bridge, char** out_json) {
    if (!bridge || !s_application || !on_owner_thread(bridge) || !out_json)
        return fail("process snapshots require the bridge owner thread");
    AK::HashMap<u64, uint64_t> view_ids;
    for (auto const* handle : bridge->views)
        view_ids.ensure(handle->view->view_id(), [handle] { return handle->id; });
    AK::JsonArray processes;
    for (auto const& process : WebView::process_snapshots(WebView::Application::process_manager()))
        MUST(processes.append(process_json(view_ids, process)));
    *out_json = strdup(processes.serialized().to_byte_string().characters());
    return *out_json ? succeed() : fail("out of memory");
}

extern "C" int32_t elaris_ladybird_end_process(ElarisLadybird* bridge, uint64_t child_id) {
    if (!bridge || !s_application || !on_owner_thread(bridge))
        return fail("ending a process requires the bridge owner thread");
    if (!WebView::end_process(WebView::Application::process_manager(), child_id))
        return fail("the process could not be ended");
    return succeed();
}

extern "C" void elaris_ladybird_free_string(char* string) {
    free(string);
}

extern "C" int32_t elaris_ladybird_set_spare_renderer(ElarisLadybird* bridge, int32_t enabled) {
    if (!bridge || !s_application || !on_owner_thread(bridge))
        return fail("spare renderer settings require the bridge owner thread");
    auto& settings = WebView::Application::settings();
    auto tabs = settings.tab_settings();
    if (tabs.keep_spare_web_content_process != (enabled != 0)) {
        tabs.keep_spare_web_content_process = enabled != 0;
        settings.set_tab_settings(tabs);
    }
    return succeed();
}
