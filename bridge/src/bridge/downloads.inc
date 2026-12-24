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

    // The user chose this path in a save dialog, so an existing file there is replaced.
    *out_download_id = s_application->file_downloader().download_file(
        WebView::IsPrivate::No, parsed.value(), AK::LexicalPath{destination},
        WebView::FileDownloader::MayReplaceDestination::Yes);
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
