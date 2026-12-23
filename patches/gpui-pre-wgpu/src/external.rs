//! Images that change by themselves, shown without drawing the window's elements again (Linux).
//!
//! GPUI builds the whole window anew for any change in it, which costs milliseconds of processor. A picture
//! that comes thirty times a second changes nothing but one texture: here it is changed in place, and the
//! window presents the scene it already has ([`turned`]).
//!
//! [`offer`]: pictures another program drew, as DMA-BUFs of the graphics card (Vulkan). Nothing is copied or
//! uploaded. A picture has several, and [`turn`] says which is shown.
//! [`offer_pixels`]: a small image of our own, changed with [`draw`].
//!
//! The owner of a `RenderImage` offers it before it is first painted. The image's own pixels are never read.
use anyhow::{Context as _, Result, bail};
use ash::vk;
use gpui::ImageId;
use parking_lot::Mutex;
use std::os::fd::{AsFd, OwnedFd};
use wgpu::hal::api::Vulkan;

/// One texture's memory, as the other program described it.
#[derive(Debug)]
pub struct External {
    pub file: OwnedFd,
    pub width: u32,
    pub height: u32,
    /// The DRM name of its pixel format (`AB24`...), and how the pixels are laid out.
    pub format: u32,
    pub modifier: u64,
    pub stride: u32,
    pub offset: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Not painted yet.
    Waiting,
    Yes,
    /// This card or driver can't open it.
    No,
}

enum Source {
    Files(Vec<External>),
    /// BGRA, and whether the texture has them yet.
    Pixels { width: u32, height: u32, bytes: Vec<u8>, sent: bool },
}

struct Live {
    id: ImageId,
    source: Source,
    /// The file shown.
    slot: usize,
    shown: Shown,
    /// It changed since its window's last frame.
    turned: bool,
}

static ALL: Mutex<Vec<Live>> = Mutex::new(Vec::new());

fn add(id: ImageId, source: Source) {
    let mut all = ALL.lock();
    all.retain(|live| live.id != id);
    all.push(Live { id, source, slot: 0, shown: Shown::Waiting, turned: false });
}

/// Uses `files` as the textures of the image `id`, until [`withdraw`].
pub fn offer(id: ImageId, files: Vec<External>) {
    add(id, Source::Files(files));
}

/// Gives the image `id` a texture of its own, empty until [`draw`].
pub fn offer_pixels(id: ImageId, width: u32, height: u32) {
    let bytes = vec![0; width as usize * height as usize * 4];
    add(id, Source::Pixels { width, height, bytes, sent: true });
}

pub fn withdraw(id: ImageId) {
    ALL.lock().retain(|live| live.id != id);
}

/// How it went with an image given to [`offer`].
pub fn shown(id: ImageId) -> Option<Shown> {
    ALL.lock().iter().find(|live| live.id == id).map(|live| live.shown)
}

/// Its textures are made (or can't be): what [`shown`] says from now on.
pub fn painted(id: ImageId, how: Shown) {
    if let Some(live) = ALL.lock().iter_mut().find(|live| live.id == id) {
        live.shown = how;
    }
}

/// What became of new pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// They are the ones it had.
    Same,
    /// A frame is all it takes: the caller asks for one.
    Live,
    /// The image wasn't painted yet.
    Waiting,
}

fn changed(live: &mut Live) -> bool {
    live.turned = live.shown == Shown::Yes;
    live.turned
}

/// Shows another of the image's files from the next frame on. True when a frame is all it takes: the caller
/// asks for one. False when the image wasn't painted yet.
pub fn turn(id: ImageId, slot: usize) -> bool {
    let mut all = ALL.lock();
    all.iter_mut().find(|live| live.id == id).is_some_and(|live| {
        live.slot = slot;
        changed(live)
    })
}

/// Gives an image of [`offer_pixels`] new pixels (BGRA, as large as offered).
pub fn draw(id: ImageId, pixels: Vec<u8>) -> Drawn {
    let mut all = ALL.lock();
    let Some(live) = all.iter_mut().find(|live| live.id == id) else {
        return Drawn::Waiting;
    };
    match &mut live.source {
        Source::Pixels { bytes, sent, .. } if bytes.len() == pixels.len() && *bytes != pixels => {
            (*bytes, *sent) = (pixels, false);
        }
        _ => return Drawn::Same,
    }
    if changed(live) { Drawn::Live } else { Drawn::Waiting }
}

/// An image changed since its window's last frame: the window has to present, even with nothing to draw anew.
pub fn turned() -> bool {
    ALL.lock().iter().any(|live| live.turned)
}

/// The file shown of the image `id`.
pub fn slot(id: ImageId) -> usize {
    ALL.lock().iter().find(|live| live.id == id).map_or(0, |live| live.slot)
}

/// A frame with the image `id` begins, and has every change up to here. The pixels its texture doesn't have
/// yet, if there are any.
pub fn frame(id: ImageId) -> Option<Vec<u8>> {
    let mut all = ALL.lock();
    let live = all.iter_mut().find(|live| live.id == id)?;
    live.turned = false;
    match &mut live.source {
        Source::Pixels { bytes, sent, .. } => (!std::mem::replace(sent, true)).then(|| bytes.clone()),
        Source::Files(_) => None,
    }
}

fn fourcc(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

/// The textures of the image `id`, when it is one of these. They are made again when the graphics device was
/// lost, so the files and pixels stay with the image.
pub(crate) fn textures(device: &wgpu::Device, id: ImageId, own: wgpu::TextureFormat) -> Option<Vec<wgpu::Texture>> {
    let mut all = ALL.lock();
    let live = all.iter_mut().find(|live| live.id == id)?;
    let made: Result<Vec<_>> = match &mut live.source {
        Source::Files(files) if files.is_empty() => Err(anyhow::anyhow!("it has no files")),
        Source::Files(files) => files.iter().map(|file| open(device, file)).collect(),
        Source::Pixels { width, height, sent, .. } => {
            *sent = false;
            Ok(vec![device.create_texture(&wgpu::TextureDescriptor {
                label: Some("live"),
                size: wgpu::Extent3d { width: *width, height: *height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: own,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })])
        }
    };
    match made {
        Ok(textures) => {
            live.shown = Shown::Yes;
            Some(textures)
        }
        Err(error) => {
            log::warn!("Another program's picture can't be shown from the graphics card: {error:#}");
            live.shown = Shown::No;
            None
        }
    }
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
