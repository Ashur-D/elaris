// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <AK/Optional.h>

#include <LibGfx/DrmRenderNode.h>
#include <LibGfx/GpuDeviceIdentity.h>

#include <sys/types.h>

namespace Elaris {

struct PresentationGpu {
    Optional<Gfx::GpuDeviceIdentity> identity;
    Optional<Gfx::DrmRenderNode> render_node;
};

// The Vulkan device behind `device`, the DRM device (either of its nodes) the window system presents on, as Ladybird's
// own Linux UI finds it. The Compositor paints there, so the window system can show its frames without copying them
// over from another GPU.
PresentationGpu presentation_gpu(dev_t device);

// Whether Vulkan starts on the presentation GPU when one was identified. Without it the Compositor
// may choose a different GPU and shared frames cannot be presented without a copy.
bool vulkan_usable(Optional<Gfx::GpuDeviceIdentity> const& preferred_device);

} // namespace Elaris
