//! The one control of a camera that lets it take fewer pictures when the room is dark. The Linux driver turns it on by
//! itself. Only the camera that OBS uses is opened, only when asked, and never to take a picture.

use std::{fs::File, io};

trait Priority {
    fn dynamic(&self) -> io::Result<bool>;
    fn fix_rate(&self) -> io::Result<()>;
}

fn apply(device: &impl Priority) -> io::Result<()> {
    if device.dynamic()? {
        device.fix_rate()?;
        if device.dynamic()? {
            return Err(io::ErrorKind::Unsupported.into());
        }
    }
    Ok(())
}

/// The camera of the walks (dev/fake_obs.py), which is no device. A release knows no such thing.
fn drawn(path: &str) -> bool {
    cfg!(feature = "dev-ui") && path == "drawn:dark"
}

/// Whether this camera slows down in the dark.
pub fn slows(path: &str) -> io::Result<bool> {
    if drawn(path) {
        return Ok(true);
    }
    open(path)?.dynamic()
}

/// Turns that off, and looks whether the camera did it.
pub fn keep_rate(path: &str) -> io::Result<()> {
    if drawn(path) {
        return Ok(());
    }
    apply(&open(path)?)
}

#[cfg(target_os = "linux")]
fn open(path: &str) -> io::Result<File> {
    use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
    let device = std::fs::canonicalize(path)?;
    if !device
        .to_str()
        .and_then(|p| p.strip_prefix("/dev/video"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        || !device.metadata()?.file_type().is_char_device()
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    File::options()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(device)
}

#[cfg(target_os = "linux")]
impl Priority for File {
    fn dynamic(&self) -> io::Result<bool> {
        control(self, 27).map(|v| v != 0)
    }
    fn fix_rate(&self) -> io::Result<()> {
        control(self, 28).map(drop)
    }
}

#[cfg(target_os = "linux")]
fn control(file: &File, number: u32) -> io::Result<i32> {
    use std::os::fd::AsRawFd;
    // VIDIOC_G_CTRL / VIDIOC_S_CTRL, V4L2_CID_EXPOSURE_AUTO_PRIORITY.
    #[repr(C)]
    struct Control {
        id: u32,
        value: i32,
    }
    let mut value = Control {
        id: 0x009a0903,
        value: 0,
    };
    let request = 0xc0085600u32 | number;
    // SAFETY: the Linux video control ABI is two 32-bit fields, borrowed for this call.
    if unsafe { libc::ioctl(file.as_raw_fd(), request as _, &mut value) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(value.value)
}

/// As OBS writes it: the name, a colon and the path, both with their own colons and hashes written out.
#[cfg(any(windows, test))]
fn usb_path(id: &str) -> Option<String> {
    let path = id.split_once(':')?.1.replace("#3A", ":").replace("#22", "#");
    path.to_ascii_lowercase().starts_with(r"\\?\usb#").then_some(path)
}

#[cfg(windows)]
fn open(id: &str) -> io::Result<File> {
    let path = usb_path(id).ok_or(io::ErrorKind::InvalidInput)?;
    File::options().read(true).write(true).open(path)
}

#[cfg(windows)]
impl Priority for File {
    fn dynamic(&self) -> io::Result<bool> {
        control(self, false).map(|v| v != 0)
    }
    fn fix_rate(&self) -> io::Result<()> {
        control(self, true).map(drop)
    }
}

#[cfg(windows)]
fn control(file: &File, set: bool) -> io::Result<i32> {
    use std::{mem::size_of, os::windows::io::AsRawHandle};
    use windows::Win32::Media::KernelStreaming::*;
    use windows_sys::Win32::System::IO::DeviceIoControl;
    let mut query = KSPROPERTY_CAMERACONTROL_S::default();
    query.Property.Anonymous.Anonymous = KSIDENTIFIER_0_0 {
        Set: PROPSETID_VIDCAP_CAMERACONTROL,
        Id: KSPROPERTY_CAMERACONTROL_AUTO_EXPOSURE_PRIORITY.0 as u32,
        Flags: if set { KSPROPERTY_TYPE_SET } else { KSPROPERTY_TYPE_GET },
    };
    query.Flags = KSPROPERTY_CAMERACONTROL_FLAGS_MANUAL as u32;
    let mut reply = query;
    let bytes = size_of::<KSPROPERTY_CAMERACONTROL_S>() as u32;
    let mut read = 0;
    // SAFETY: both structures live until the synchronous call returns.
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            IOCTL_KS_PROPERTY,
            (&raw const query).cast(),
            bytes,
            (&raw mut reply).cast(),
            bytes,
            &mut read,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if !set && read < bytes {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok(reply.Value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    struct Fake {
        value: Cell<Option<bool>>,
        writes: Cell<u32>,
        refused: bool,
    }
    impl Priority for Fake {
        fn dynamic(&self) -> io::Result<bool> {
            self.value.get().ok_or(io::ErrorKind::Unsupported.into())
        }
        fn fix_rate(&self) -> io::Result<()> {
            self.writes.set(self.writes.get() + 1);
            if !self.refused {
                self.value.set(Some(false));
            }
            Ok(())
        }
    }
    #[test]
    fn check_support_and_verify_each_change() {
        let mut device = Fake {
            value: Cell::new(None),
            writes: Cell::new(0),
            refused: false,
        };
        assert!(apply(&device).is_err());
        assert_eq!(device.writes.get(), 0);
        device.value.set(Some(true));
        apply(&device).unwrap();
        apply(&device).unwrap();
        assert_eq!(device.writes.get(), 1);
        device.value.set(Some(true));
        device.refused = true;
        assert!(apply(&device).is_err());
        device.refused = false;
        apply(&device).unwrap();
        assert_eq!(device.writes.get(), 3);
    }

    #[test]
    fn only_a_camera_is_opened() {
        // As win-dshow writes them (encode_dstr).
        assert_eq!(
            usb_path(r"HD Webcam#3A 2:\\?\usb#22vid_0001&pid_0002&mi_00#22global").as_deref(),
            Some(r"\\?\usb#vid_0001&pid_0002&mi_00#global")
        );
        for other in [
            "",
            "OBS Virtual Camera:",
            r"Capture:\\?\pci#22ven",
            r"\\.\PhysicalDrive0",
            "Name:C#3A\\file",
        ] {
            assert_eq!(usb_path(other), None, "{other}");
        }
        #[cfg(target_os = "linux")]
        for other in ["/dev/null", "/dev/video", "/dev/videos/1", "/etc/passwd", "/no/such"] {
            assert!(slows(other).is_err() && keep_rate(other).is_err(), "{other}");
        }
    }
}
