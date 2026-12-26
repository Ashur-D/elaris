static void prompt_download_path(u64 view_id, AK::ByteString const& filename,
                                 WebView::BrowsingSession::DownloadPathReply reply) {
    auto* bridge = s_application ? s_application->host : nullptr;
    if (bridge && bridge->callback) {
        for (auto* handle : bridge->views) {
            if (handle->view->view_id() != view_id)
                continue;
            // A page cannot leave an unlimited number of bodies waiting on native dialogs.
            if (!handle->id || handle->popup_closed || handle->download_prompts.size() >= 8)
                break;
            auto request = ++bridge->next_request;
            handle->download_prompts.emplace(request, AK::move(reply));
            auto name = Web::sanitize_suggested_download_filename(filename).to_byte_string();
            emit(handle, ELARIS_LADYBIRD_DOWNLOAD_PROMPT, name.characters(), 0, request);
            return;
        }
    }
    reply({});
}

extern "C" void elaris_ladybird_set_download_prompt(ElarisLadybirdView* handle, int32_t ask) {
    if (!handle || !on_owner_thread(handle->bridge))
        return;
    auto& prompt = handle->view->session().prompt_download_path;
    if (ask)
        prompt = prompt_download_path;
    else
        prompt = {};
}

extern "C" int32_t elaris_ladybird_has_download_prompt(ElarisLadybirdView* handle) {
    return handle && on_owner_thread(handle->bridge) && !handle->download_prompts.empty();
}

// The picker returns only a path. It can't authorize replacing a particular file, so leave
// collision handling to FileDownloader's exclusive rename at completion.
static bool valid_download_destination(AK::LexicalPath const& path) {
    return path.is_absolute() && !FileSystem::is_directory(path.string()) && !download_path_in_use(path);
}

extern "C" int32_t elaris_ladybird_reply_to_download(ElarisLadybirdView* handle, uint64_t request_id,
                                                     char const* path) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("download choice requires a view on its initialization thread");
    auto pending = handle->download_prompts.extract(request_id);
    if (pending.empty())
        return succeed();
    auto& reply = pending.mapped();
    if (!path || handle->view->session().retired()) {
        reply({});
        return succeed();
    }
    AK::LexicalPath destination{path};
    if (!valid_download_destination(destination)) {
        reply({});
        return fail("the chosen download destination is unavailable");
    }
    reply(AK::move(destination));
    return succeed();
}

extern "C" int32_t elaris_ladybird_set_download_directory(ElarisLadybird* bridge, char const* path) {
    if (!bridge)
        return fail("bridge is required");
    if (!on_owner_thread(bridge))
        return fail("download directory must be set on the initialization thread");
    if (!path) {
        s_download_directory_override.clear();
        return succeed();
    }
    AK::LexicalPath directory{AK::ByteString{path}};
    if (!directory.is_absolute())
        return fail("download directory must be an absolute path");
    s_download_directory_override = directory.string();
    return succeed();
}

extern "C" int32_t elaris_ladybird_start_download(ElarisLadybird* bridge, char const* input_url,
                                                  char const* suggested_filename, uint64_t* out_download_id) {
    if (out_download_id)
        *out_download_id = 0;
    if (!bridge || !input_url || !out_download_id)
        return fail("bridge, URL, and download id output are required");
    if (!on_owner_thread(bridge))
        return fail("download must start on the initialization thread");
    auto parsed = URL::Parser::basic_parse(AK::StringView(input_url, std::char_traits<char>::length(input_url)));
    if (!parsed.has_value() || !parsed->scheme().is_one_of("http"sv, "https"sv))
        return fail("download URL must use HTTP or HTTPS");

    auto filename =
        suggested_filename && suggested_filename[0] ? AK::ByteString{suggested_filename} : parsed->basename();
    if (filename.is_empty())
        filename = AK::ByteString{"download"};
    auto destination = s_application->default_path_for_downloaded_file(filename);
    if (destination.is_error())
        return fail("could not select a destination in the Downloads directory");

    *out_download_id = s_application->file_downloader().download_file(
        WebView::IsPrivate::No, parsed.value(), destination.release_value(),
        WebView::FileDownloader::MayReplaceDestination::No);
    return succeed();
}

extern "C" int32_t elaris_ladybird_start_download_to(ElarisLadybird* bridge, char const* input_url,
                                                     char const* destination, uint64_t* out_download_id) {
    if (out_download_id)
        *out_download_id = 0;
    if (!bridge || !input_url || !destination || !destination[0] || !out_download_id)
        return fail("bridge, URL, destination, and download id output are required");
    if (!on_owner_thread(bridge))
        return fail("download must start on the initialization thread");
    auto parsed = URL::Parser::basic_parse(AK::StringView(input_url, std::char_traits<char>::length(input_url)));
    if (!parsed.has_value() || !parsed->scheme().is_one_of("http"sv, "https"sv))
        return fail("download URL must use HTTP or HTTPS");

    AK::LexicalPath path{destination};
    if (!valid_download_destination(path))
        return fail("the chosen download destination is unavailable");
    *out_download_id = s_application->file_downloader().download_file(
        WebView::IsPrivate::No, parsed.value(), AK::move(path), WebView::FileDownloader::MayReplaceDestination::No);
    return succeed();
}

extern "C" int32_t elaris_ladybird_cancel_download(ElarisLadybird* bridge, uint64_t download_id) {
    if (!bridge)
        return fail("bridge is required");
    if (!on_owner_thread(bridge))
        return fail("download cancellation must run on the initialization thread");
    s_application->file_downloader().cancel_download(download_id);
    return succeed();
}

extern "C" int32_t elaris_ladybird_pause_download(ElarisLadybird* bridge, uint64_t download_id, int32_t pause) {
    if (!bridge || !on_owner_thread(bridge))
        return fail("pausing a download must run on the initialization thread");
    if (pause)
        s_application->file_downloader().pause_download(download_id);
    else
        s_application->file_downloader().resume_download(download_id);
    return succeed();
}

extern "C" int32_t elaris_ladybird_suspend_downloads(ElarisLadybird* bridge) {
    if (!bridge || !on_owner_thread(bridge))
        return fail("download shutdown must run on the initialization thread");
    // Resumable transfers pause, so Ladybird restores them next launch; the rest cannot continue.
    auto& downloader = s_application->file_downloader();
    downloader.pause_active_downloads();
    downloader.cancel_unresumable_downloads();
    return succeed();
}

extern "C" int32_t elaris_ladybird_cancel_active_downloads(ElarisLadybird* bridge) {
    if (!bridge)
        return fail("bridge is required");
    if (!on_owner_thread(bridge))
        return fail("download shutdown must run on the initialization thread");
    Vector<u64> active_ids;
    for (auto const& download : s_application->file_downloader().downloads()) {
        if (WebView::FileDownloader::status_is_active(download.status))
            active_ids.append(download.id);
    }
    for (auto id : active_ids)
        s_application->file_downloader().cancel_download(id);
    return succeed();
}
