//! Windows: a layered window on top of the others, which never takes the focus, stays out of the taskbar and Alt+Tab,
//! and lets every click through while locked. Its picture is in the computer's memory, so it is right with two
//! graphics cards, and Windows puts it together with the game.
use crate::paint::pixels;
use crate::pixels::Area;
use crate::webview::{self, Web};
use crate::{say, Chat, Hold, Result};
use serde_json::json;
use std::io::BufRead;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Accessibility::{SetWinEventHook, HWINEVENTHOOK},
        HiDpi::*,
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
        WindowsAndMessaging::*,
    },
};

/// The core wrote something.
const LINE: u32 = WM_APP;
/// The screens may have changed, or the computer woke up.
const SCREENS: u32 = WM_APP + 1;
/// Another program came to the front.
const FRONT: u32 = WM_APP + 2;
/// The core closed the pipe, or is gone.
const GONE: u32 = WM_APP + 3;
/// Not in `windows-sys` with the features used here.
const MOUSE_LEAVE: u32 = 0x02A3;
/// How long Windows may refuse the picture before a new window is tried.
const REFUSED: Duration = Duration::from_secs(15);

unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_POWERBROADCAST | WM_SETTINGCHANGE => {
            PostMessageW(hwnd, SCREENS, 0, 0);
            1
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

/// A game that is itself on top of everything goes over us when it comes to the front: this tells us to go back.
unsafe extern "system" fn front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    PostMessageW(null_mut(), FRONT, 0, 0);
}

struct Monitor {
    name: String,
    area: RECT,
    dpi: i32,
}
unsafe extern "system" fn monitor(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(m, &mut info.monitorInfo) != 0 {
        let long = info
            .szDevice
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(info.szDevice.len());
        let (mut dpi, mut y) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
        let monitors = &mut *(data as *mut Vec<Monitor>);
        let found = Monitor {
            name: String::from_utf16_lossy(&info.szDevice[..long]),
            area: info.monitorInfo.rcMonitor,
            dpi: dpi.max(1) as i32,
        };
        let first = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
        monitors.insert(if first { 0 } else { monitors.len() }, found);
    }
    1
}

/// The window's picture, kept between frames so that only what changed is copied.
struct Sheet {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    size: (i32, i32),
}
impl Sheet {
    unsafe fn new(size: (i32, i32)) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                // From the top down.
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if dc.is_null() || bitmap.is_null() || bits.is_null() {
            let error = std::io::Error::last_os_error();
            DeleteDC(dc);
            return Err(error.into());
        }
        let old = SelectObject(dc, bitmap);
        Ok(Self {
            dc,
            bitmap,
            old,
            bits: bits.cast(),
            size,
        })
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        // SAFETY: made together in `new` and used nowhere else.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

struct Window {
    hwnd: HWND,
    sheet: Option<Sheet>,
    shown: bool,
    /// The style and the capture rule it has.
    had: Option<(bool, bool)>,
    placed: Option<Area>,
    /// Since when Windows doesn't take its picture.
    refused: Option<Instant>,
}
impl Window {
    unsafe fn top(&self) {
        let keep = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER;
        SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, keep);
    }
    unsafe fn hide(&mut self) {
        if std::mem::take(&mut self.shown) {
            ShowWindow(self.hwnd, SW_HIDE);
        }
        self.sheet = None;
    }
    /// False: Windows refuses to keep it out of captures.
    unsafe fn rules(&mut self, chat: &Chat) -> bool {
        if self.had == Some((chat.through(), chat.capture)) {
            return true;
        }
        let style = WS_EX_TOOLWINDOW
            | WS_EX_LAYERED
            | WS_EX_NOACTIVATE
            | WS_EX_TOPMOST
            | if chat.through() { WS_EX_TRANSPARENT } else { 0 };
        SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style as isize);
        let rule = if chat.capture { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        if SetWindowDisplayAffinity(self.hwnd, rule) == 0 && chat.capture {
            return false;
        }
        self.had = Some((chat.through(), chat.capture));
        true
    }
    unsafe fn show(&mut self, chat: &Chat, screen: &RECT, damage: &[Area]) -> Result {
        let area = pixels(chat.place, chat.scale);
        let canvas = &chat.paint.canvas;
        let mut changed = damage.iter().fold(Area::new(0, 0, 0, 0), |all, part| all.join(*part));
        if self.sheet.as_ref().is_none_or(|sheet| sheet.size != (area.w, area.h)) {
            self.sheet = Some(Sheet::new((area.w, area.h))?);
            changed = canvas.area();
        }
        let Some(sheet) = &self.sheet else { return Ok(()) };
        let moved = self.placed != Some(area);
        if moved && self.shown && changed.is_empty() {
            // Windows still has the picture: only the place is new.
            let (x, y) = (screen.left + area.x, screen.top + area.y);
            let how = SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER;
            if SetWindowPos(self.hwnd, null_mut(), x, y, 0, 0, how) != 0 {
                self.placed = Some(area);
                return Ok(());
            }
        }
        if !changed.is_empty() || moved || !self.shown {
            // What the last frame gave to Windows has to be read before the memory changes.
            GdiFlush();
            let long = (area.w * area.h * 4) as usize;
            // SAFETY: the bitmap is this large and lives as long as `sheet`.
            canvas.copy(
                changed,
                std::slice::from_raw_parts_mut(sheet.bits, long),
                area.w as usize * 4,
            );
            let to = POINT {
                x: screen.left + area.x,
                y: screen.top + area.y,
            };
            let size = SIZE { cx: area.w, cy: area.h };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let dirty = RECT {
                left: changed.x,
                top: changed.y,
                right: changed.x + changed.w,
                bottom: changed.y + changed.h,
            };
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: null_mut(),
                pptDst: &to,
                psize: &size,
                hdcSrc: sheet.dc,
                pptSrc: &POINT::default(),
                crKey: 0,
                pblend: &blend,
                dwFlags: ULW_ALPHA,
                prcDirty: if self.shown && !changed.is_empty() {
                    &dirty
                } else {
                    null()
                },
            };
            #[cfg(feature = "test-support")]
            let refused = crate::last::refused();
            #[cfg(not(feature = "test-support"))]
            let refused = false;
            if refused || UpdateLayeredWindowIndirect(self.hwnd, &info) == 0 {
                let error = std::io::Error::last_os_error();
                // The next one starts over, with all of it.
                (self.sheet, self.placed) = (None, None);
                return Err(error.into());
            }
            self.placed = Some(area);
        }
        if !self.shown {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            self.top();
            self.shown = true;
        }
        Ok(())
    }
}

fn cursor(chat: &Chat, at: (i32, i32)) -> *const u16 {
    match chat
        .drag
        .as_ref()
        .map_or_else(|| chat.hold(at.0, at.1), |drag| drag.hold)
    {
        Hold::Button(_) | Hold::Tool(false) => IDC_HAND,
        Hold::Tool(true) | Hold::Split(..) => IDC_SIZEWE,
        Hold::Move(true) if chat.drag.is_none() => IDC_HAND,
        Hold::Move(_) => IDC_SIZEALL,
        Hold::Pull(0, _) => IDC_SIZENS,
        Hold::Pull(_, 0) => IDC_SIZEWE,
        Hold::Pull(a, b) if a == b => IDC_SIZENWSE,
        Hold::Pull(..) => IDC_SIZENESW,
    }
}

pub(crate) fn run(mut chat: Chat) -> Result {
    // SAFETY: this thread alone owns the window and its picture. Windows fills `monitors` before
    // `EnumDisplayMonitors` returns, and the thread that reads the pipe only posts messages.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let name = windows_sys::w!("Streamerz Chat");
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(dispatch),
            hInstance: instance,
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassW(&class);
        if chat.paint.web {
            chat.web = Web::open(chat.page["id"].as_str().unwrap_or_default());
            if chat.web.is_none() {
                return webview::missing();
            }
        }
        let style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let none = null_mut();
        // Owned by the page, it stays above it.
        let owner = chat.web.as_ref().map_or(none, Web::hwnd);
        let hwnd = CreateWindowExW(style, name, name, WS_POPUP, 0, 0, 1, 1, owner, none, instance, null());
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let window = hwnd as usize;
        let (tx, rx) = std::sync::mpsc::sync_channel::<String>(64);
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(|line| line.ok()) {
                if tx.send(line).is_err() {
                    break;
                }
                PostMessageW(window as HWND, LINE, 0, 0);
            }
            PostMessageW(window as HWND, GONE, 0, 0);
        });
        let event = EVENT_SYSTEM_FOREGROUND;
        SetWinEventHook(
            event,
            event,
            null_mut(),
            Some(front),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );

        let mut window = Window {
            hwnd,
            sheet: None,
            shown: false,
            had: None,
            placed: None,
            refused: None,
        };
        let mut turned = 0;
        let mut monitors: Vec<Monitor> = Vec::new();
        let mut on: Option<(i32, i32, i32, i32, i32)> = None;
        loop {
            if monitors.is_empty() {
                let list = (&mut monitors as *mut Vec<Monitor>) as isize;
                EnumDisplayMonitors(null_mut(), null(), Some(monitor), list);
                let names: Vec<&String> = monitors.iter().map(|m| &m.name).collect();
                say(json!({"backend": "windows", "screens": names}));
            }
            let found = monitors.iter().find(|m| m.name == chat.screen).or(monitors.first());
            if let Some(m) = found {
                let now = (m.area.left, m.area.top, m.area.right, m.area.bottom, m.dpi);
                chat.scale = m.dpi as f32 / 96.;
                let points = |n: i32| (n as f32 / chat.scale) as i32;
                chat.bounds = (points(now.2 - now.0), points(now.3 - now.1));
                if on != Some(now) {
                    on = Some(now);
                    window.placed = None;
                    chat.again();
                }
                if chat.ready() {
                    if !window.rules(&chat) {
                        // Never in the capture of someone who asked for it not to be.
                        window.hide();
                        say(json!({"unavailable": "capture"}));
                        return Ok(());
                    }
                    let frame = chat.frame();
                    let area = pixels(chat.place, chat.scale);
                    let top = chat.top();
                    if let Some(web) = &mut chat.web {
                        let bar = (top as f32 * chat.scale).round() as i32;
                        let (left, top) = (m.area.left + area.x, m.area.top + area.y);
                        let at = RECT {
                            left,
                            top: top + bar,
                            right: left + area.w,
                            bottom: top + area.h.max(bar + 1),
                        };
                        if !web.place(at, chat.locked, chat.capture) {
                            window.hide();
                            say(json!({"unavailable": "capture"}));
                            return Ok(());
                        }
                        web.configure(&chat.page);
                    }
                    if frame.empty {
                        window.hide();
                    } else if let Err(error) = window.show(&chat, &m.area, &frame.damage) {
                        // A screen that changes or a locked computer can do this: it is tried again for a while.
                        let (w, h) = (chat.paint.canvas.w, chat.paint.canvas.h);
                        let scale = chat.scale;
                        let why = format!("Windows didn't take its picture ({w}x{h}, scale {scale}): {error}");
                        let now = Instant::now();
                        if window.refused.is_none() {
                            say(json!({"note": why}));
                        }
                        if now - *window.refused.get_or_insert(now) > REFUSED {
                            return Err(why.into());
                        }
                        let again = now + Duration::from_secs(1);
                        chat.until = Some(chat.until.map_or(again, |at| at.min(again)));
                    } else if window.refused.take().is_some() {
                        say(json!({"note": "Windows takes its picture again"}));
                    }
                }
            }
            match chat.until {
                Some(at) => {
                    let left = at.saturating_duration_since(Instant::now()).as_millis() as u32 + 1;
                    if SetTimer(hwnd, 1, left, None) == 0 {
                        return Err(std::io::Error::last_os_error().into());
                    }
                }
                None => {
                    KillTimer(hwnd, 1);
                }
            }
            let mut msg = MSG::default();
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                return Err("Windows told it to quit".into());
            }
            // The page has windows and timers of its own on this thread.
            if msg.hwnd != hwnd && !msg.hwnd.is_null() {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                continue;
            }
            match msg.message {
                WM_TIMER if msg.wParam == 1 => {
                    (chat.dirty, chat.until) = (true, None);
                }
                LINE => {
                    if let Ok(line) = rx.try_recv() {
                        chat.command(serde_json::from_str(&line)?);
                    }
                }
                GONE => return Ok(()),
                SCREENS => {
                    monitors.clear();
                    chat.dirty = true;
                }
                FRONT => {
                    if let Some(web) = &chat.web {
                        web.top();
                    }
                    if window.shown {
                        window.top();
                    }
                }
                MOUSE_LEAVE => chat.left(),
                WM_MOUSEWHEEL => {
                    // Where it is on the desktop, unlike the others say it.
                    let mut at = POINT {
                        x: i32::from(msg.lParam as i16),
                        y: i32::from((msg.lParam >> 16) as i16),
                    };
                    ScreenToClient(hwnd, &mut at);
                    // 120 is a step. A fine wheel says less at a time.
                    turned -= i32::from((msg.wParam >> 16) as i16);
                    let steps = turned / 120;
                    turned -= steps * 120;
                    let point = |n: i32| (n as f32 / chat.scale) as i32;
                    if steps != 0 {
                        chat.wheel((point(at.x), point(at.y)), steps);
                    }
                }
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE => {
                    let press = match msg.message {
                        WM_LBUTTONDOWN => {
                            SetCapture(hwnd);
                            Some(true)
                        }
                        WM_LBUTTONUP => {
                            ReleaseCapture();
                            Some(false)
                        }
                        _ => {
                            let mut track = TRACKMOUSEEVENT {
                                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            TrackMouseEvent(&mut track);
                            None
                        }
                    };
                    let point = |n: i32| (n as f32 / chat.scale) as i32;
                    let at = (
                        point(i32::from(msg.lParam as i16)),
                        point(i32::from((msg.lParam >> 16) as i16)),
                    );
                    // Where it is on the desktop, which the window doesn't move.
                    let global = (msg.pt.x as f32 / chat.scale, msg.pt.y as f32 / chat.scale);
                    chat.pointer(at, global, press);
                    SetCursor(LoadCursorW(null_mut(), cursor(&chat, at)));
                }
                _ => {
                    DispatchMessageW(&msg);
                    if IsWindow(hwnd) == 0 {
                        return Err("another program closed its window".into());
                    }
                }
            }
        }
    }
}
