extern "C" int32_t elaris_ladybird_set_visible(ElarisLadybirdView* handle, int32_t visible) {
    if (!handle)
        return fail("view is required");
    if (!on_owner_thread(handle->bridge))
        return fail("visibility must change on the initialization thread");
    handle->view->set_system_visibility_state(visible ? Web::HTML::VisibilityState::Visible
                                                      : Web::HTML::VisibilityState::Hidden);
    // HeadlessWebView assumes it is the only tab in its window. A background Elaris tab must not stay current.
    handle->view->set_current_tab_of_window(visible != 0);
    if (visible && extension_eligible(handle)) {
        handle->bridge->last_active_extension_view = handle;
        if (handle->extensions_dirty)
            s_application->send_extensions(*handle);
        s_application->show_next_extension_prompt();
    }
    // Shown while its pages saved their history for a sleep, the tab stays awake. Ladybird drops the request without
    // a word then, so answer it here.
    if (visible && std::exchange(handle->discard_requested_by_host, false))
        emit_discard(*handle, false);
    return succeed();
}

extern "C" int32_t elaris_ladybird_resize(ElarisLadybirdView* handle, int32_t width, int32_t height,
                                          double device_pixel_ratio) {
    if (!handle || width <= 0 || height <= 0 || !(device_pixel_ratio > 0))
        return fail("view, positive dimensions and a positive device pixel ratio are required");
    if (!on_owner_thread(handle->bridge))
        return fail("resize must run on the initialization thread");
#if defined(AK_OS_MACOS)
    handle->view->resize_hosted_view(handle->id, width, height, device_pixel_ratio);
#else
    handle->view->set_viewport({width, height}, device_pixel_ratio);
#endif
#if defined(AK_OS_LINUX)
    apply_web_fullscreen(*handle);
#endif
    return succeed();
}

// The displayed frame's CPU bitmap. Backing stores are reused, so the bitmap can be larger than the frame.
static RefPtr<Gfx::Bitmap> displayed_bitmap(ElarisLadybirdView const& handle, Gfx::IntSize& size,
                                            double& device_pixel_ratio) {
    auto frame = handle.view->backing_stores().displayed_frame();
    if (!frame.has_value() || !frame->shared_image_buffer || frame->size.is_empty())
        return nullptr;
    auto bitmap = frame->shared_image_buffer->bitmap_if_present();
    if (!bitmap)
        return nullptr;
    size = {std::min(frame->size.width(), bitmap->width()), std::min(frame->size.height(), bitmap->height())};
    device_pixel_ratio = frame->device_pixel_ratio;
    return bitmap;
}

extern "C" int32_t elaris_ladybird_frame(ElarisLadybirdView* handle, ElarisLadybirdFrame* out_frame) {
    if (!handle || !out_frame)
        return fail("view and output frame are required");
    if (!on_owner_thread(handle->bridge))
        return fail("frames must be read on the initialization thread");
    Gfx::IntSize size;
    double device_pixel_ratio = 1;
    if (!displayed_bitmap(*handle, size, device_pixel_ratio)) {
#if defined(AK_OS_MACOS) || defined(AK_OS_LINUX)
        // A frame shared with the host's GPU may have no CPU bitmap at all.
        auto displayed = handle->view->backing_stores().displayed_frame();
        if (handle->view->gpu_frames() && displayed.has_value() && !displayed->size.is_empty()) {
            *out_frame = {displayed->size.width(),
                          displayed->size.height(),
                          displayed->size.width() * 4,
                          ELARIS_LADYBIRD_PIXEL_FORMAT_RGBA8,
                          displayed->device_pixel_ratio,
                          0,
                          0,
                          displayed->size.width(),
                          displayed->size.height(),
                          handle->view->serial()};
            return succeed();
        }
#endif
        s_last_error.clear();
        return ELARIS_LADYBIRD_NO_FRAME;
    }
    auto damage = size == handle->copied_size ? handle->view->damage().intersected({{}, size}) : Gfx::IntRect{{}, size};
    *out_frame = {size.width(),       size.height(),
                  size.width() * 4,   ELARIS_LADYBIRD_PIXEL_FORMAT_RGBA8,
                  device_pixel_ratio, damage.x(),
                  damage.y(),         damage.width(),
                  damage.height(),    handle->view->serial()};
    return succeed();
}

// Copies one row of native-order pixels as opaque RGBA bytes. The format is fixed per call and the
// buffers cannot overlap, so the compiler vectorizes the loop. Inlined, GCC at -O2 loses the
// no-overlap hint and copies one pixel at a time, about twice as slow.
template <bool swap_red_blue>
[[gnu::noinline]] static void copy_row_as_rgba(u32 const* __restrict source, uint8_t* __restrict destination,
                                               int width) {
    for (int x = 0; x < width; ++x) {
        auto pixel = source[x];
        if constexpr (swap_red_blue)
            pixel = (pixel & 0x0000ff00U) | ((pixel >> 16) & 0xffU) | ((pixel & 0xffU) << 16);
        pixel |= 0xff000000U;
        std::memcpy(destination + static_cast<size_t>(x) * 4, &pixel, sizeof(pixel));
    }
}

extern "C" int32_t elaris_ladybird_copy_frame(ElarisLadybirdView* handle, uint8_t* rgba, size_t length) {
    if (!handle || !rgba)
        return fail("view and pixel buffer are required");
    if (!on_owner_thread(handle->bridge))
        return fail("frames must be read on the initialization thread");
    Gfx::IntSize size;
    double device_pixel_ratio = 1;
    auto bitmap = displayed_bitmap(*handle, size, device_pixel_ratio);
    if (!bitmap)
        return fail("the view has no frame to copy");
    auto row_length = static_cast<size_t>(size.width()) * 4;
    if (length != row_length * static_cast<size_t>(size.height()))
        return fail("pixel buffer does not match the displayed frame");

    // Whole pixels at a time: the source is BGRx or RGBx in native order; the host wants RGBA bytes.
    auto red_is_low_byte =
        bitmap->format() == Gfx::BitmapFormat::RGBA8888 || bitmap->format() == Gfx::BitmapFormat::RGBx8888;
    for (int y = 0; y < size.height(); ++y) {
        auto* destination = rgba + static_cast<size_t>(y) * row_length;
        if (red_is_low_byte)
            copy_row_as_rgba<false>(bitmap->scanline(y), destination, size.width());
        else
            copy_row_as_rgba<true>(bitmap->scanline(y), destination, size.width());
    }
    handle->copied_size = size;
    handle->view->clear_damage();
    return succeed();
}

extern "C" int32_t elaris_ladybird_gpu_frames_supported() {
#if defined(AK_OS_MACOS)
    return 1;
#elif defined(AK_OS_LINUX) && defined(USE_VULKAN_DMABUF_IMAGES)
    // Without a working Vulkan the Compositor paints on the CPU, so the host shows bitmaps instead.
    return Elaris::vulkan_usable(s_presentation_gpu.identity) ? 1 : 0;
#else
    return 0;
#endif
}

extern "C" int32_t elaris_ladybird_set_gpu_frames(ElarisLadybirdView* handle, int32_t enabled) {
    if (!handle)
        return fail("view is required");
    if (!on_owner_thread(handle->bridge))
        return fail("frame presentation must change on the initialization thread");
#if defined(AK_OS_MACOS) || (defined(AK_OS_LINUX) && defined(USE_VULKAN_DMABUF_IMAGES))
    if (!handle->view->set_gpu_frames(enabled != 0))
        return fail("no GPU is available to share frames with");
    return succeed();
#else
    (void)enabled;
    return fail("GPU frames are not available on this platform");
#endif
}

extern "C" int32_t elaris_ladybird_set_remote_layer(ElarisLadybirdView* handle, int32_t enabled) {
    if (!handle)
        return fail("view is required");
    if (!on_owner_thread(handle->bridge))
        return fail("frame presentation must change on the initialization thread");
#if defined(AK_OS_MACOS)
    handle->view->set_hosts_remote_layer(enabled != 0);
    return succeed();
#else
    (void)enabled;
    return fail("remote layers are only available on macOS");
#endif
}

extern "C" int32_t elaris_ladybird_request_snapshot(ElarisLadybirdView* handle, uint64_t revision) {
    if (!handle)
        return fail("view is required");
    if (!on_owner_thread(handle->bridge))
        return fail("snapshots must be requested on the initialization thread");
    // A reply belongs to this view instance and navigation, even if its host id is reused.
    auto* bridge = handle->bridge;
    auto id = handle->id;
    auto generation = std::weak_ptr(handle->snapshot_generation);
    auto navigation = *handle->snapshot_generation;
    handle->view->take_frame_snapshot([bridge, id, generation, navigation,
                                       revision](Optional<Gfx::ShareableBitmap> snapshot) {
        auto current = generation.lock();
        if (!current || *current != navigation)
            return;
        auto it =
            std::find_if(bridge->views.begin(), bridge->views.end(), [id](auto const* view) { return view->id == id; });
        if (it == bridge->views.end() || (*it)->snapshot_generation != current)
            return;
        auto const* bitmap = snapshot.has_value() && snapshot->is_valid() ? snapshot->bitmap() : nullptr;
        emit_bitmap(*it, ELARIS_LADYBIRD_SNAPSHOT, bitmap, revision);
    });
    return succeed();
}

extern "C" int32_t elaris_ladybird_gpu_frame(ElarisLadybirdView* handle, ElarisLadybirdGpuFrame* out_frame) {
    if (!handle || !out_frame)
        return fail("view and output frame are required");
    if (!on_owner_thread(handle->bridge))
        return fail("frames must be read on the initialization thread");
#if defined(AK_OS_MACOS)
    auto* blitter = handle->view->blitter();
    if (!blitter)
        return fail("the view does not present GPU frames");
    auto frame = handle->view->backing_stores().displayed_frame();
    if (!frame.has_value() || !frame->shared_image_buffer || frame->size.is_empty()) {
        s_last_error.clear();
        return ELARIS_LADYBIRD_NO_FRAME;
    }
    auto const& source = frame->shared_image_buffer->iosurface_handle();
    // The backing store can be larger than the frame, which is its top-left corner.
    auto width = std::min(frame->size.width(), static_cast<int>(source.width()));
    auto height = std::min(frame->size.height(), static_cast<int>(source.height()));
    void* copy = nullptr;
    switch (blitter->copy(source.core_foundation_pointer(), width, height, handle->view->serial(), &copy)) {
    case Elaris::FrameBlitter::Result::Copied:
        handle->view->did_copy_frame();
        break;
    case Elaris::FrameBlitter::Result::Busy:
        s_last_error.clear();
        return ELARIS_LADYBIRD_BUSY;
    case Elaris::FrameBlitter::Result::Failed:
        return fail("could not copy the frame on the GPU");
    }
    *out_frame = {};
    out_frame->io_surface = copy;
    out_frame->width = width;
    out_frame->height = height;
    out_frame->device_pixel_ratio = frame->device_pixel_ratio;
    out_frame->serial = handle->view->serial();
    return succeed();
#elif defined(AK_OS_LINUX) && defined(USE_VULKAN_DMABUF_IMAGES)
    if (!handle->view->gpu_frames())
        return fail("the view does not present GPU frames");
    auto frame = handle->view->backing_stores().displayed_frame();
    if (!frame.has_value() || !frame->shared_image_buffer || frame->size.is_empty()) {
        s_last_error.clear();
        return ELARIS_LADYBIRD_NO_FRAME;
    }
    auto const* dmabuf = frame->shared_image_buffer->linux_dmabuf_handle();
    if (!dmabuf && frame->shared_image_buffer->bitmap_if_present()) {
        s_last_error.clear();
        return ELARIS_LADYBIRD_BITMAP_FRAME;
    }
    if (!dmabuf || dmabuf->planes.size() != 1)
        return fail("the frame is not a single-plane dmabuf");
    if (!frame->bitmap_id.has_value()) {
        s_last_error.clear();
        return ELARIS_LADYBIRD_NO_FRAME;
    }
    auto const& plane = dmabuf->planes[0];
    if (plane.object_index >= dmabuf->objects.size())
        return fail("the frame's dmabuf plane has no object");
    // The host owns the descriptor it is given, so it keeps the buffer past this view's own use of it.
    auto fd = dup(dmabuf->objects[plane.object_index].fd());
    if (fd < 0)
        return fail("could not duplicate the frame's dmabuf descriptor");
    *out_frame = {};
    out_frame->dmabuf_fd = fd;
    out_frame->dmabuf_offset = plane.offset;
    out_frame->dmabuf_stride = plane.pitch;
    out_frame->dmabuf_modifier = dmabuf->modifier;
    out_frame->dmabuf_format = dmabuf->drm_format;
    out_frame->dmabuf_width = dmabuf->size.width();
    out_frame->dmabuf_height = dmabuf->size.height();
    out_frame->bitmap_id = *frame->bitmap_id;
    // The backing store can be larger than the frame, which is its top-left corner.
    out_frame->width = std::min(frame->size.width(), dmabuf->size.width());
    out_frame->height = std::min(frame->size.height(), dmabuf->size.height());
    out_frame->device_pixel_ratio = frame->device_pixel_ratio;
    out_frame->serial = handle->view->serial();
    handle->view->did_take_frame(*frame->bitmap_id);
    return succeed();
#else
    return fail("GPU frames are not available on this platform");
#endif
}

extern "C" int32_t elaris_ladybird_release_frames(ElarisLadybirdView* handle, uint64_t completed_serial) {
    if (!handle)
        return fail("view is required");
    if (!on_owner_thread(handle->bridge))
        return fail("frames must be released on the initialization thread");
#if defined(AK_OS_MACOS)
    if (auto* blitter = handle->view->blitter())
        blitter->release_completed(completed_serial);
#elif defined(AK_OS_LINUX)
    handle->view->release_read(completed_serial);
#else
    (void)completed_serial;
#endif
    return succeed();
}
