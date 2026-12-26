use super::*;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::*,
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
        WindowsAndMessaging::*,
    },
};

unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_POWERBROADCAST => {
            PostMessageW(hwnd, WM_APP + 1, 0, 0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

unsafe extern "system" fn monitor(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(m, &mut info.monitorInfo) != 0 {
        let len = info
            .szDevice
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(info.szDevice.len());
        let name = String::from_utf16_lossy(&info.szDevice[..len]);
        let mut dpi = 96;
        let mut y = 96;
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
        let monitors = &mut *(data as *mut Vec<(String, RECT, i32)>);
        let screen = (name, info.monitorInfo.rcMonitor, dpi.max(1) as i32);
        if info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0 {
            monitors.insert(0, screen);
        } else {
            monitors.push(screen);
        }
    }
    1
}

unsafe fn draw(hwnd: HWND, chat: &mut Chat, rect: RECT, dpi: i32) -> Result {
    let logical = |n: i32| n * 96 / dpi;
    let physical = |n: i32| n * dpi / 96;
    chat.place
        .fit(logical(rect.right - rect.left), logical(rect.bottom - rect.top));
    let p = chat.place;
    let origin = POINT {
        x: rect.left + physical(p.x),
        y: rect.top + physical(p.y),
    };
    let size = SIZE {
        cx: physical(p.w),
        cy: physical(p.h),
    };
    let style = WS_EX_TOOLWINDOW
        | WS_EX_LAYERED
        | WS_EX_NOACTIVATE
        | WS_EX_TOPMOST
        | if chat.locked { WS_EX_TRANSPARENT } else { 0 };
    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style as isize);
    if SetWindowDisplayAffinity(hwnd, if chat.capture { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) == 0 && chat.capture
    {
        // Never show a window the user asked to keep private if Windows refuses.
        ShowWindow(hwnd, SW_HIDE);
        println!("{}", json!({"unavailable":"capture"}));
        return Err(std::io::Error::last_os_error().into());
    }
    // System memory works across adapters. DWM does the final composition.
    let dc = CreateCompatibleDC(null_mut());
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            biHeight: -size.cy,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() || dc.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    let old = SelectObject(dc, bitmap);
    let pixels = chat.frame();
    if dpi == 96 {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast(), pixels.len())
    } else {
        let source = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biWidth: p.w,
                biHeight: -p.h,
                ..info.bmiHeader
            },
            ..Default::default()
        };
        StretchDIBits(
            dc,
            0,
            0,
            size.cx,
            size.cy,
            0,
            0,
            p.w,
            p.h,
            pixels.as_ptr().cast(),
            &source,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let ok = UpdateLayeredWindow(
        hwnd,
        null_mut(),
        &origin,
        &size,
        dc,
        &POINT::default(),
        0,
        &blend,
        ULW_ALPHA,
    );
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    if ok == 0 {
        return Err("UpdateLayeredWindow failed".into());
    }
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
    Ok(())
}

pub(super) fn run(mut chat: Chat) -> Result {
    // SAFETY: only this thread owns the handles. Windows borrows the monitors vector
    // synchronously and never retains its address. The pipe reader posts only a wakeup.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let name = windows_sys::w!("Streamerz Chat");
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(dispatch),
            hInstance: instance,
            lpszClassName: name,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            name,
            name,
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let window = hwnd as usize;
        let (tx, rx) = std::sync::mpsc::sync_channel(16);
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(|l| l.ok()) {
                if tx.send(line).is_err() {
                    break;
                }
                PostMessageW(window as HWND, WM_APP, 0, 0);
            }
            PostMessageW(window as HWND, WM_CLOSE, 0, 0);
        });
        let mut monitors: Vec<(String, RECT, i32)> = Vec::new();
        loop {
            if monitors.is_empty() {
                EnumDisplayMonitors(
                    null_mut(),
                    null(),
                    Some(monitor),
                    (&mut monitors as *mut Vec<(String, RECT, i32)>) as isize,
                );
                println!(
                    "{}",
                    json!({"backend":"windows","screens":monitors.iter().map(|m|&m.0).collect::<Vec<_>>()})
                );
            }
            let (_, rect, dpi) = monitors
                .iter()
                .find(|m| m.0 == chat.screen)
                .or_else(|| monitors.first())
                .ok_or("No screens")?;
            if chat.dirty {
                draw(hwnd, &mut chat, *rect, *dpi)?;
                KillTimer(hwnd, 1);
                let wait = chat.timeout();
                if wait > 0 && SetTimer(hwnd, 1, wait as u32, None) == 0 {
                    return Err(std::io::Error::last_os_error().into());
                }
            }
            let mut msg = MSG::default();
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                return Ok(());
            }
            match msg.message {
                WM_TIMER if msg.wParam == 1 => chat.dirty = true,
                WM_APP => {
                    if let Ok(line) = rx.try_recv() {
                        chat.command(serde_json::from_str(&line)?)
                    }
                }
                m if m == WM_APP + 1 => {
                    monitors.clear();
                    chat.dirty = true;
                }
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE => {
                    let button = match msg.message {
                        WM_LBUTTONDOWN => {
                            SetCapture(hwnd);
                            Some(true)
                        }
                        WM_LBUTTONUP => {
                            ReleaseCapture();
                            Some(false)
                        }
                        _ => None,
                    };
                    chat.pointer(
                        msg.lParam as i16 as i32 * 96 / dpi,
                        (msg.lParam >> 16) as i16 as i32 * 96 / dpi,
                        button,
                    );
                }
                _ => {
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}
