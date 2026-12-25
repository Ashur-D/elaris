#if defined(AK_OS_MACOS)
// Pauses the media a view is playing, and resumes only what such a pause stopped, so the media keys act on what the
// person was watching.
static constexpr auto pause_media_script = R"js((() => {
    for (const media of document.querySelectorAll('video, audio')) {
        if (!media.paused) {
            media.__elarisResume = true;
            media.pause();
        }
    }
})())js"sv;

static constexpr auto resume_media_script = R"js((() => {
    for (const media of document.querySelectorAll('video, audio')) {
        if (media.__elarisResume) {
            media.__elarisResume = false;
            const playing = media.play();
            if (playing && playing.catch)
                playing.catch(() => {});
        }
    }
})())js"sv;

// Runs on the owner thread. The media playing in a tab is the target, and failing that the focused tab is.
static void media_command(ElarisLadybird& bridge, Elaris::MediaCommand command) {
    ElarisLadybirdView* target = nullptr;
    for (auto* view : bridge.views) {
        if (!view->picture_in_picture && view->view->is_playing_audio()) {
            target = view;
            break;
        }
    }
    if (!target && bridge.focused_view && !bridge.focused_view->picture_in_picture)
        target = bridge.focused_view;
    if (!target)
        return;
    bool pause = command == Elaris::MediaCommand::Pause ||
                 (command == Elaris::MediaCommand::Toggle && target->view->is_playing_audio());
    target->view->run_javascript(MUST(String::from_utf8(pause ? pause_media_script : resume_media_script)));
}
#endif

// Shows the playing tab in Now Playing, or clears it when no tab is playing.
static void update_now_playing(ElarisLadybird& bridge) {
#if defined(AK_OS_MACOS)
    if (!bridge.media_controls)
        return;
    for (auto const* view : bridge.views) {
        if (!view->picture_in_picture && view->view->is_playing_audio()) {
            bridge.media_controls->set_now_playing(to_utf8(view->view->title()), true);
            return;
        }
    }
    bridge.media_controls->clear_now_playing();
#else
    (void)bridge;
#endif
}
