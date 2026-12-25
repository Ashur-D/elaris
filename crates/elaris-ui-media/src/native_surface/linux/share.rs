//! Which dmabuf layouts a GPU can render frames into and share, asked before any window exists.

use ash::{khr, vk};

/// The layouts the GPU at DRM device number `device` (either of its nodes) can render
/// [`DRM_FORMAT_ARGB8888`](super::DRM_FORMAT_ARGB8888) frames into and export as single-plane
/// dmabufs. Empty when no Vulkan device is at that node or its driver can't share images.
#[allow(unsafe_code)]
pub fn shareable_modifiers(device: u64) -> Vec<u64> {
    // SAFETY: loads the system's Vulkan loader, as wgpu does for the windows.
    let Ok(entry) = (unsafe { ash::Entry::load() }) else {
        return Vec::new();
    };
    let application = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
    let info = vk::InstanceCreateInfo::default().application_info(&application);
    // SAFETY: `info` and what it borrows outlive the call.
    let Ok(instance) = (unsafe { entry.create_instance(&info, None) }) else {
        return Vec::new();
    };
    // SAFETY: the instance is live and Vulkan 1.1, and `physical` is one of its devices.
    let modifiers = unsafe { instance.enumerate_physical_devices() }
        .unwrap_or_default()
        .into_iter()
        .find(|&physical| unsafe { is_at(&instance, physical, device) })
        .map(|physical| unsafe { modifiers_of(&instance, physical) })
        .unwrap_or_default();
    // SAFETY: nothing made from the instance is left.
    unsafe { instance.destroy_instance(None) };
    modifiers
}

/// Whether `physical` can share dmabufs in explicit layouts and has `device` as a DRM node.
///
/// # Safety
/// `physical` belongs to the live, Vulkan 1.1 `instance`.
#[allow(unsafe_code)]
unsafe fn is_at(instance: &ash::Instance, physical: vk::PhysicalDevice, device: u64) -> bool {
    // SAFETY: the caller's promise.
    let Ok(extensions) = (unsafe { instance.enumerate_device_extension_properties(physical) }) else {
        return false;
    };
    let has = |name| extensions.iter().any(|e| e.extension_name_as_c_str() == Ok(name));
    if ![
        ash::ext::physical_device_drm::NAME,
        ash::ext::image_drm_format_modifier::NAME,
        ash::ext::external_memory_dma_buf::NAME,
        khr::external_memory_fd::NAME,
    ]
    .into_iter()
    .all(has)
    {
        return false;
    }
    let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
    let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut drm);
    // SAFETY: the caller's promise; the device has the extension the chained struct is from.
    unsafe { instance.get_physical_device_properties2(physical, &mut properties) };
    let is = |has, major, minor| has == vk::TRUE && libc::makedev(major as u32, minor as u32) == device;
    is(drm.has_primary, drm.primary_major, drm.primary_minor) || is(drm.has_render, drm.render_major, drm.render_minor)
}

/// # Safety
/// As for [`is_at`], which was true for `physical`.
#[allow(unsafe_code)]
unsafe fn modifiers_of(instance: &ash::Instance, physical: vk::PhysicalDevice) -> Vec<u64> {
    let query = |list: &mut vk::DrmFormatModifierPropertiesListEXT<'_>| {
        let mut properties = vk::FormatProperties2::default().push_next(list);
        // SAFETY: the caller's promise. The list either asks for the count or borrows a writable
        // slice of that length.
        unsafe { instance.get_physical_device_format_properties2(physical, FORMAT, &mut properties) };
    };
    let mut list = vk::DrmFormatModifierPropertiesListEXT::default();
    query(&mut list);
    let mut entries = vec![vk::DrmFormatModifierPropertiesEXT::default(); list.drm_format_modifier_count as usize];
    query(&mut vk::DrmFormatModifierPropertiesListEXT::default().drm_format_modifier_properties(&mut entries));
    entries
        .into_iter()
        .filter(|entry| {
            entry.drm_format_modifier_plane_count == 1
                && entry
                    .drm_format_modifier_tiling_features
                    .contains(vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::SAMPLED_IMAGE)
        })
        .map(|entry| entry.drm_format_modifier)
        // SAFETY: the caller's promise.
        .filter(|&modifier| unsafe { exports(instance, physical, modifier) })
        .collect()
}

const FORMAT: vk::Format = vk::Format::B8G8R8A8_UNORM;

/// # Safety
/// As for [`modifiers_of`].
#[allow(unsafe_code)]
unsafe fn exports(instance: &ash::Instance, physical: vk::PhysicalDevice, modifier: u64) -> bool {
    let mut layout = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
        .drm_format_modifier(modifier)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let mut external = vk::PhysicalDeviceExternalImageFormatInfo::default()
        .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
    let info = vk::PhysicalDeviceImageFormatInfo2::default()
        .format(FORMAT)
        .ty(vk::ImageType::TYPE_2D)
        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
        .usage(
            vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST,
        )
        .push_next(&mut external)
        .push_next(&mut layout);
    let mut shared = vk::ExternalImageFormatProperties::default();
    let mut properties = vk::ImageFormatProperties2::default().push_next(&mut shared);
    // SAFETY: the caller's promise; both chains hold structs of extensions the device has.
    unsafe { instance.get_physical_device_image_format_properties2(physical, &info, &mut properties) }.is_ok()
        && shared
            .external_memory_properties
            .external_memory_features
            .contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_unknown_device_shares_nothing() {
        assert!(super::shareable_modifiers(u64::MAX).is_empty());
    }
}
