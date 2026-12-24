#if defined(AK_OS_LINUX)
static constexpr auto FULLSCREEN_LAYOUT_LIMIT = AK::Duration::from_milliseconds(2000);
static constexpr auto FULLSCREEN_SIZE_LIMIT = AK::Duration::from_milliseconds(80);
static constexpr auto FULLSCREEN_PROBE_INTERVAL = AK::Duration::from_milliseconds(16);
// A fast video can give two frames before the Compositor has the page's new drawing.
static constexpr auto FULLSCREEN_SHOW_DELAY = AK::Duration::from_milliseconds(48);
static constexpr auto FULLSCREEN_SHOW_LIMIT = AK::Duration::from_milliseconds(150);
static constexpr auto FULLSCREEN_SHOW_INTERVAL = AK::Duration::from_milliseconds(4);
static constexpr auto FULLSCREEN_QUICK_REPLY = AK::Duration::from_milliseconds(16);

static void report_fullscreen_laid_out(ElarisLadybirdView& handle) {
    auto wait = AK::move(handle.fullscreen_wait);
    wait->stop();
    emit(&handle, ELARIS_LADYBIRD_FULLSCREEN_LAID_OUT);
}

static void await_fullscreen_frames(ElarisLadybirdView* handle, NonnullRefPtr<Core::Timer> wait, bool still) {
    // A running animation can finish one old frame after layout. If nothing painted throughout
    // the resize, a still page may only produce the single frame we need.
    auto target = still ? handle->fullscreen_start_serial + 1 : handle->view->serial() + 2;
    handle->fullscreen_probe = Core::Timer::create_repeating(
        FULLSCREEN_SHOW_INTERVAL, [=, weak_view = handle->view->make_weak_ptr(), laid_out = MonotonicTime::now()] {
            if (!weak_view)
                return;
            if (handle->fullscreen_wait != wait) {
                handle->fullscreen_probe->stop();
                return;
            }
            auto waited = MonotonicTime::now() - laid_out;
            if (waited < FULLSCREEN_SHOW_DELAY || (handle->view->serial() < target && waited < FULLSCREEN_SHOW_LIMIT) ||
                !handle->view->shows_frame_of_its_size())
                return;
            handle->fullscreen_probe->stop();
            report_fullscreen_laid_out(*handle);
        });
    handle->fullscreen_probe->start();
}

enum class LastReply {
    None,
    Quick,
    Slow,
};

// Asks the page's main thread for a reply it can only give between tasks. The first one means the page has its new
// size. After that a slow one means the page has just laid out, and two quick ones a frame apart suggest it did so in
// between. Later tasks of a heavy page are not waited for. The page then still has to show a frame of its new size.
static void probe_fullscreen_layout(ElarisLadybirdView* handle, NonnullRefPtr<Core::Timer> wait, LastReply last) {
    auto weak_view = handle->view->make_weak_ptr();
    auto asked = MonotonicTime::now();
    handle->view->selected_text()->when_resolved([=](ByteString const&) {
        if (!weak_view || handle->fullscreen_wait != wait)
            return;
        auto now = MonotonicTime::now();
        auto reply = now - asked < FULLSCREEN_QUICK_REPLY ? LastReply::Quick : LastReply::Slow;
        auto serial = handle->view->serial();
        auto quick_pair = reply == LastReply::Quick && last == LastReply::Quick;
        auto sized = handle->view->shows_frame_of_its_size();
        if (!sized) {
            handle->view->fit_backing_stores();
        } else if (quick_pair && serial != handle->fullscreen_start_serial) {
            report_fullscreen_laid_out(*handle);
            return;
        }
        auto laid_out = (last != LastReply::None && reply == LastReply::Slow) || (quick_pair && sized);
        Core::EventLoop::current().deferred_invoke([=] {
            if (!weak_view || handle->fullscreen_wait != wait)
                return;
            if (laid_out) {
                await_fullscreen_frames(handle, wait, serial == handle->fullscreen_start_serial);
                return;
            }
            handle->fullscreen_probe = Core::Timer::create_single_shot(FULLSCREEN_PROBE_INTERVAL, [=] {
                if (weak_view && handle->fullscreen_wait == wait)
                    probe_fullscreen_layout(handle, wait, reply);
            });
            handle->fullscreen_probe->start();
        });
    });
}

// A heavy page can take half a second to lay out anew. The host shows the frame it has until then.
static void await_fullscreen_layout(ElarisLadybirdView& handle) {
    auto wait = Core::Timer::create_single_shot(FULLSCREEN_LAYOUT_LIMIT,
                                                [weak_view = handle.view->make_weak_ptr(), handle = &handle] {
                                                    if (weak_view)
                                                        report_fullscreen_laid_out(*handle);
                                                });
    handle.fullscreen_start_serial = handle.view->serial();
    handle.fullscreen_wait = wait;
    wait->start();
    probe_fullscreen_layout(&handle, wait, LastReply::None);
}

// The page waits for this before it changes anything, so with its new size it lays out once and not twice.
static void apply_web_fullscreen(ElarisLadybirdView& handle) {
    auto size_wait = AK::move(handle.fullscreen_size_wait);
    if (!size_wait)
        return;
    size_wait->stop();
    handle.view->set_is_fullscreen(handle.web_fullscreen ? Web::ViewportIsFullscreen::Yes
                                                         : Web::ViewportIsFullscreen::No);
    handle.view->fit_backing_stores();
    await_fullscreen_layout(handle);
}
#endif

static void set_web_fullscreen(ElarisLadybirdView& handle, bool fullscreen) {
    if (handle.web_fullscreen == fullscreen)
        return;
#if defined(AK_OS_LINUX)
    apply_web_fullscreen(handle);
    if (auto wait = AK::move(handle.fullscreen_wait))
        wait->stop();
    if (auto probe = AK::move(handle.fullscreen_probe))
        probe->stop();
#endif
    handle.web_fullscreen = fullscreen;
    // The host hears first, so it can hold on to the frame in the old layout.
    emit(&handle, ELARIS_LADYBIRD_WEB_FULLSCREEN, {}, fullscreen);
#if defined(AK_OS_LINUX)
    handle.fullscreen_size_wait = Core::Timer::create_single_shot(
        FULLSCREEN_SIZE_LIMIT, [weak_view = handle.view->make_weak_ptr(), handle = &handle] {
            if (weak_view)
                apply_web_fullscreen(*handle);
        });
    handle.fullscreen_size_wait->start();
#else
    handle.view->set_is_fullscreen(fullscreen ? Web::ViewportIsFullscreen::Yes : Web::ViewportIsFullscreen::No);
#endif
}

extern "C" int32_t elaris_ladybird_exit_web_fullscreen(ElarisLadybirdView* handle) {
    if (!handle || !on_owner_thread(handle->bridge))
        return fail("fullscreen exit requires the view owner thread");
    if (handle->web_fullscreen)
        handle->view->exit_fullscreen();
    return succeed();
}
