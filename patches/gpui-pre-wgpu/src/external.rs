//! Textures of images that change by themselves (Streamerz patch, `crates/streamerz-live`): empty ones, and those
//! another program drew, opened from the memory of the graphics card.
use anyhow::{Context as _, Result, bail};
use ash::vk;
use gpui::ImageId;
use std::os::fd::AsFd;
use streamerz_live::{External, Wanted};
use wgpu::hal::api::Vulkan;

fn fourcc(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

/// The textures of the image `id`, when it is one of these.
pub(crate) fn textures(device: &wgpu::Device, id: ImageId, own: wgpu::TextureFormat) -> Option<Vec<wgpu::Texture>> {
    streamerz_live::wanted(id, |wanted| {
        let files = match wanted {
            Wanted::Hole => return Some(vec![blank(device, 1, 1, own)]),
            Wanted::Own { width, height } => return Some(vec![blank(device, width, height, own)]),
            Wanted::Files(files) => files,
        };
        let made: Result<Vec<_>> = match files {
            [] => Err(anyhow::anyhow!("it has no files")),
            files => files.iter().map(|file| open(device, file)).collect(),
        };
        made.inspect_err(|error| {
            log::warn!("Another program's picture can't be shown from the graphics card: {error:#}");
        })
        .ok()
    })
}

fn blank(device: &wgpu::Device, width: u32, height: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("live"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn open(device: &wgpu::Device, external: &External) -> Result<wgpu::Texture> {
    if !device.features().contains(wgpu::Features::VULKAN_EXTERNAL_MEMORY_DMA_BUF) {
        bail!("the driver has no DMA-BUF import");
    }
    // DRM names bytes from the last one, Vulkan from the first.
    let (format, raw) = match external.format {
        f if f == fourcc(b"AB24") || f == fourcc(b"XB24") => (wgpu::TextureFormat::Rgba8Unorm, vk::Format::R8G8B8A8_UNORM),
        f if f == fourcc(b"AR24") || f == fourcc(b"XR24") => (wgpu::TextureFormat::Bgra8Unorm, vk::Format::B8G8R8A8_UNORM),
        other => bail!("the pixel format {other:#x} is unknown"),
    };
    let size = wgpu::Extent3d { width: external.width, height: external.height, depth_or_array_layers: 1 };
    let file = external.file.as_fd().try_clone_to_owned().context("its file is gone")?;
    // SAFETY: the device is Vulkan's (checked by `as_hal`), the layout was just accepted by the driver, the file
    // is a copy given to Vulkan, and the descriptions of the raw and the wrapped texture are the same.
    unsafe {
        let hal = device.as_hal::<Vulkan>().context("the window isn't drawn with Vulkan")?;
        supported(&hal, raw, external)?;
        let texture = hal
            .texture_from_dmabuf_fd(
                file,
                &wgpu::hal::TextureDescriptor {
                    label: Some("external"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::wgt::TextureUses::RESOURCE,
                    memory_flags: wgpu::hal::MemoryFlags::empty(),
                    view_formats: vec![],
                },
                external.modifier,
                external.stride.into(),
                external.offset.into(),
            )
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        drop(hal);
        Ok(device.create_texture_from_hal::<Vulkan>(
            texture,
            &wgpu::TextureDescriptor {
                label: Some("external"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            // Its content is the other program's: a change of layout from "unknown" could clear it.
            wgpu::wgt::TextureUses::RESOURCE,
        ))
    }
}

/// Asks the driver before the import: a layout it doesn't know is an error of ours in Vulkan, not an answer.
///
/// # Safety
/// `hal` is a live device.
unsafe fn supported(hal: &wgpu::hal::vulkan::Device, format: vk::Format, external: &External) -> Result<()> {
    let mut modifier = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
        .drm_format_modifier(external.modifier)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let mut from = vk::PhysicalDeviceExternalImageFormatInfo::default()
        .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
    let ask = vk::PhysicalDeviceImageFormatInfo2::default()
        .format(format)
        .ty(vk::ImageType::TYPE_2D)
        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
        .usage(vk::ImageUsageFlags::SAMPLED)
        .push_next(&mut from)
        .push_next(&mut modifier);
    let mut memory = vk::ExternalImageFormatProperties::default();
    let mut answer = vk::ImageFormatProperties2::default().push_next(&mut memory);
    let instance = hal.shared_instance().raw_instance();
    // SAFETY: the instance made this device, and every structure lives until the call returns.
    unsafe { instance.get_physical_device_image_format_properties2(hal.raw_physical_device(), &ask, &mut answer) }
        .map_err(|error| anyhow::anyhow!("the layout {:#x} is unknown here ({error})", external.modifier))?;
    let most = answer.image_format_properties.max_extent;
    let can = memory.external_memory_properties.external_memory_features;
    if external.width > most.width || external.height > most.height {
        bail!("it is too large");
    }
    if !can.contains(vk::ExternalMemoryFeatureFlags::IMPORTABLE) {
        bail!("the driver doesn't open this layout");
    }
    Ok(())
}
