//! A web page in the window on Windows, drawn by the WebView2 that comes with the system. Its processes exist only
//! while such a window is open. It lies under the window of the bar and the edges, takes the clicks and the keys while
//! unlocked, and lets everything through while locked. The page keeps nothing on the disk and has no way back here.
//!
//! WebView2 is COM: its interfaces are named here by their place in Microsoft's own list of methods (`Core.dll` of the
//! SDK), so no library of theirs has to come along.
use crate::{say, Result};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::core::{GUID, PCWSTR};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{
        Com::{CoInitializeEx, CoTaskMemAlloc, CoTaskMemFree, StructuredStorage::*, COINIT_APARTMENTTHREADED},
        LibraryLoader::*,
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        Registry::*,
    },
    UI::WindowsAndMessaging::*,
};

type Com = *mut c_void;
const OK: i32 = 0;

/// Calls method `at` of a COM object, `IUnknown`'s three included.
macro_rules! call {
    ($on:expr, $at:expr $(, $arg:expr => $kind:ty)*) => {{
        let on: Com = $on;
        let table = *on.cast::<*const *const c_void>();
        let method: unsafe extern "system" fn(Com $(, $kind)*) -> i32 = std::mem::transmute(*table.add($at));
        method(on $(, $arg)*)
    }};
}

const ENVIRONMENT_10: GUID = GUID::from_u128(0xEE0EB9DF_6F12_46CE_B53F_3F47B9C928E0);
const CONTROLLER_2: GUID = GUID::from_u128(0xC979903E_D4CA_4228_92EB_47EE3FA96EAB);
const WEBVIEW_13: GUID = GUID::from_u128(0xF75F09A8_667E_4983_88D6_C8773F315E84);
const WEBVIEW_8: GUID = GUID::from_u128(0xE9632730_6E1E_43AB_B7B8_7B2C9E62E094);
const FAILED_2: GUID = GUID::from_u128(0x4DAB9422_46FA_4C3E_A5D2_41D2071D3680);
const OPTIONS: GUID = GUID::from_u128(0x2FDE08A8_1E9A_4766_8C05_95A9CEB9D1C5);
const ENVIRONMENT_MADE: GUID = GUID::from_u128(0x4E8A3389_C9D8_4BD2_B6B5_124FEE6CC14D);
const CONTROLLER_MADE: GUID = GUID::from_u128(0x6C4819F3_C9B7_4260_8127_C9F5BDE7F68C);
const NAVIGATED: GUID = GUID::from_u128(0xD33A35BF_1C49_4F98_93AB_006E0533FE1C);
const FAILED: GUID = GUID::from_u128(0x79E0AEA4_990B_42D9_AA1D_0FCC2E5BC7F1);
const ASKED: GUID = GUID::from_u128(0x15E1C6A3_C72A_4DF3_91D7_D097FBEC6BFD);
const NEW_WINDOW: GUID = GUID::from_u128(0xD4C185FE_C81C_4989_97AF_2D3FA7AB5651);
const SCRIPT_ADDED: GUID = GUID::from_u128(0xB99369F3_9B11_47B5_BC6F_8E7895FCEA17);
const PICTURED: GUID = GUID::from_u128(0x697E05E9_3D8F_45FA_96F4_8FFE1EDEDAF5);
const UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_C000_000000000046);

fn same(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
unsafe fn read(text: PCWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    let long = (0..).take_while(|n| *text.add(*n) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(text, long))
}
/// Another interface of the same object. The caller releases it.
unsafe fn other(on: Com, kind: &GUID) -> Option<Com> {
    let mut found: Com = null_mut();
    let done = call!(on, 0, kind => *const GUID, &mut found => *mut Com);
    (done == OK && !found.is_null()).then_some(found)
}
unsafe fn release(on: Com) {
    if !on.is_null() {
        call!(on, 2);
    }
}

type Then = Box<dyn Fn(usize, usize)>;
/// What WebView2 calls when something is done: one method, with two values.
#[repr(C)]
struct Handler {
    table: &'static [*const c_void; 4],
    count: AtomicU32,
    kind: GUID,
    then: Then,
}
struct Table([*const c_void; 4]);
// SAFETY: addresses of functions, which never change.
unsafe impl Sync for Table {}
static HANDLER: Table = Table([
    find as *const c_void,
    keep as *const c_void,
    drop_handler as *const c_void,
    invoke as *const c_void,
]);
unsafe extern "system" fn find(this: *mut Handler, kind: *const GUID, to: *mut Com) -> i32 {
    if same(&*kind, &(*this).kind) || same(&*kind, &UNKNOWN) {
        keep(this);
        *to = this.cast();
        return OK;
    }
    *to = null_mut();
    E_NOINTERFACE
}
unsafe extern "system" fn keep(this: *mut Handler) -> u32 {
    (*this).count.fetch_add(1, Ordering::Relaxed) + 1
}
unsafe extern "system" fn drop_handler(this: *mut Handler) -> u32 {
    let left = (*this).count.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        drop(Box::from_raw(this));
    }
    left
}
unsafe extern "system" fn invoke(this: *mut Handler, a: usize, b: usize) -> i32 {
    ((*this).then)(a, b);
    OK
}
/// Gives `with` a handler for the time of the call. Whoever wants it longer keeps it.
unsafe fn handler<T>(kind: GUID, then: impl Fn(usize, usize) + 'static, with: impl FnOnce(Com) -> T) -> T {
    let made = Box::into_raw(Box::new(Handler {
        table: &HANDLER.0,
        count: AtomicU32::new(1),
        kind,
        then: Box::new(then),
    }));
    let done = with(made.cast());
    drop_handler(made);
    done
}

/// How the browser is started. It lives as long as the process.
#[repr(C)]
struct Options {
    table: &'static [*const c_void; 11],
}
struct OptionsTable([*const c_void; 11]);
// SAFETY: as above.
unsafe impl Sync for OptionsTable {}
static OPTIONS_TABLE: OptionsTable = OptionsTable([
    options_find as *const c_void,
    options_count as *const c_void,
    options_count as *const c_void,
    options_arguments as *const c_void,
    options_ignore as *const c_void,
    options_language as *const c_void,
    options_ignore as *const c_void,
    options_version as *const c_void,
    options_ignore as *const c_void,
    options_account as *const c_void,
    options_ignore as *const c_void,
]);
static START: OptionsHolder = OptionsHolder(Options {
    table: &OPTIONS_TABLE.0,
});
struct OptionsHolder(Options);
// SAFETY: it has nothing that changes.
unsafe impl Sync for OptionsHolder {}
unsafe extern "system" fn options_find(this: Com, kind: *const GUID, to: *mut Com) -> i32 {
    let ours = same(&*kind, &OPTIONS) || same(&*kind, &UNKNOWN);
    *to = if ours { this } else { null_mut() };
    if ours {
        OK
    } else {
        E_NOINTERFACE
    }
}
unsafe extern "system" fn options_count(_: Com) -> u32 {
    1
}
unsafe fn give(text: &str, to: *mut *mut u16) -> i32 {
    let text = wide(text);
    let copy = CoTaskMemAlloc(text.len() * 2).cast::<u16>();
    if copy.is_null() {
        return E_OUTOFMEMORY;
    }
    copy.copy_from_nonoverlapping(text.as_ptr(), text.len());
    *to = copy;
    OK
}
unsafe extern "system" fn options_arguments(_: Com, to: *mut *mut u16) -> i32 {
    // An overlay plays its sounds with nobody there to click, and a page that eats memory is stopped.
    give(
        "--autoplay-policy=no-user-gesture-required --js-flags=--max-old-space-size=512",
        to,
    )
}
unsafe extern "system" fn options_language(_: Com, to: *mut *mut u16) -> i32 {
    give("", to)
}
unsafe extern "system" fn options_version(_: Com, to: *mut *mut u16) -> i32 {
    // The first with private windows for a page. An older one is offered to be updated by Windows itself.
    give("104.0.1293.44", to)
}
unsafe extern "system" fn options_account(_: Com, to: *mut i32) -> i32 {
    *to = 0;
    OK
}
unsafe extern "system" fn options_ignore(_: Com, _: usize) -> i32 {
    OK
}

/// Where Windows says the engine is, for everyone or for this user.
unsafe fn library() -> Option<HMODULE> {
    let key = wide(r"SOFTWARE\Microsoft\EdgeUpdate\ClientState\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}");
    let value = wide("EBWebView");
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let mut path = [0u16; 1024];
        let mut long = size_of_val(&path) as u32;
        let how = RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY;
        let to = path.as_mut_ptr().cast();
        if RegGetValueW(root, key.as_ptr(), value.as_ptr(), how, null_mut(), to, &mut long) == ERROR_SUCCESS {
            let folder = read(path.as_ptr());
            let file = wide(&format!(
                r"{}\EBWebView\x64\EmbeddedBrowserWebView.dll",
                folder.trim_end_matches('\\')
            ));
            // Its neighbours are looked for beside it, and nowhere a stranger could put one.
            let how = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
            let found = LoadLibraryExW(file.as_ptr(), null_mut(), how);
            if !found.is_null() {
                return Some(found);
            }
        }
    }
    None
}

struct Page {
    hwnd: HWND,
    controller: Cell<Com>,
    view: Cell<Com>,
    wanted: RefCell<Value>,
    had: RefCell<Value>,
    script: RefCell<Vec<u16>>,
    /// How often that script was given, and whether the page waits for it to be loaded.
    given: Cell<u32>,
    waiting: Cell<bool>,
    size: Cell<(i32, i32)>,
    waits: Cell<u32>,
    locked: Cell<bool>,
}
/// Of the page's window, made again after an error or on time.
const AGAIN: usize = 1;
const RELOAD: usize = 2;

impl Page {
    /// Tried again with growing waits, and said once it happens again.
    unsafe fn fail(&self) {
        let tries = self.waits.get();
        if tries == 1 {
            say(json!({"page": "failed"}));
        }
        self.waits.set(tries + 1);
        SetTimer(self.hwnd, AGAIN, 1000 << tries.min(6), None);
    }
    unsafe fn load(&self) {
        KillTimer(self.hwnd, AGAIN);
        let url = wide(self.had.borrow()["url"].as_str().unwrap_or_default());
        if !self.view.get().is_null() && call!(self.view.get(), 5, url.as_ptr() => PCWSTR) != OK {
            self.fail();
        }
    }
    /// Nobody scrolls a locked page, so its scroll bar isn't drawn over the game. It keeps its room: nothing moves.
    unsafe fn bars(&self) {
        let color = if self.locked.get() {
            "transparent transparent"
        } else {
            ""
        };
        let script = wide(&format!("document.documentElement.style.scrollbarColor='{color}'"));
        let view = self.view.get();
        if !view.is_null() {
            call!(view, 29, script.as_ptr() => PCWSTR, null_mut() => Com);
        }
    }
    /// What runs before every page: of all that was asked for, only the last stays.
    unsafe fn give(&'static self) {
        let view = self.view.get();
        let forget = move |id: &[u16]| {
            if !id.is_empty() {
                call!(view, 28, id.as_ptr() => PCWSTR);
            }
        };
        forget(&self.script.take());
        let turn = self.given.get() + 1;
        self.given.set(turn);
        let source = wide(&injected(&self.had.borrow()));
        let done = handler(
            SCRIPT_ADDED,
            move |_, id| {
                // SAFETY: the page is never freed. The name of the script is given for the time of the call.
                unsafe {
                    let id = wide(&read(id as PCWSTR));
                    if self.given.get() != turn {
                        return forget(&id);
                    }
                    self.script.replace(if id.len() > 1 { id } else { Vec::new() });
                    if self.waiting.take() {
                        self.load();
                    }
                }
            },
            |then| call!(view, 27, source.as_ptr() => PCWSTR, then => Com),
        );
        if done != OK && self.waiting.take() {
            self.load();
        }
    }

    unsafe fn fit(&self) {
        let controller = self.controller.get();
        if !controller.is_null() {
            let (right, bottom) = self.size.get();
            let all = RECT {
                left: 0,
                top: 0,
                right,
                bottom,
            };
            call!(controller, 6, all => RECT);
        }
    }

    unsafe fn apply(&'static self) {
        let (controller, view) = (self.controller.get(), self.view.get());
        let (o, had) = (self.wanted.borrow().clone(), self.had.borrow().clone());
        if controller.is_null() || o.is_null() || o == had {
            return;
        }
        if had["transparent"] != o["transparent"] {
            if let Some(v13) = other(view, &WEBVIEW_13) {
                let mut profile: Com = null_mut();
                if call!(v13, 3 + 102, &mut profile => *mut Com) == OK && !profile.is_null() {
                    // Dark, or as Windows is.
                    call!(profile, 3 + 6, if o["transparent"] == true { 2 } else { 0 } => i32);
                    release(profile);
                }
                release(v13);
            }
        }
        if let Some(sound) = other(view, &WEBVIEW_8) {
            call!(sound, 3 + 78 + 3, i32::from(o["muted"] == true) => i32);
            release(sound);
        }
        if let Some(color) = other(controller, &CONTROLLER_2) {
            let back = if o["transparent"] == true { 0 } else { u32::MAX };
            call!(color, 3 + 23 + 1, back => u32);
            release(color);
        }
        call!(controller, 8, o["zoom"].as_f64().unwrap_or(100.) / 100. => f64);
        match o["reloadSeconds"].as_u64().unwrap_or(0) {
            0 => KillTimer(self.hwnd, RELOAD),
            every => SetTimer(self.hwnd, RELOAD, every as u32 * 1000, None) as i32,
        };
        self.had.replace(o.clone());
        if ["url", "css", "script"].iter().any(|key| had[*key] != o[*key]) {
            self.waits.set(0);
            self.waiting.set(true);
            self.give();
        } else if crate::backdrop::changed(&had, &o) {
            self.give();
            let now = wide(&crate::backdrop::script(&o));
            call!(view, 29, now.as_ptr() => PCWSTR, null_mut() => Com);
        }
    }

    /// The engine is there: closed to everything but showing a page.
    unsafe fn ready(&'static self, controller: Com) {
        call!(controller, 1);
        let mut view: Com = null_mut();
        if call!(controller, 25, &mut view => *mut Com) != OK || view.is_null() {
            say(json!({"unavailable": "engine"}));
            std::process::exit(0);
        }
        self.controller.set(controller);
        self.view.set(view);
        let mut settings: Com = null_mut();
        if call!(view, 3, &mut settings => *mut Com) == OK {
            // Messages to us, the bar at the bottom, tools, the menu, our objects, and zoom by the wheel.
            for setter in [6, 10, 12, 14, 16, 18] {
                call!(settings, setter, 0 => i32);
            }
            release(settings);
        }
        let mut token = 0i64;
        handler(
            NAVIGATED,
            |_, args| unsafe {
                const CANCELLED: i32 = 14;
                let (args, mut well, mut why) = (args as Com, 0, 0);
                call!(args, 3, &mut well => *mut i32);
                call!(args, 4, &mut why => *mut i32);
                if well != 0 {
                    self.waits.set(0);
                    self.bars();
                    say(json!({"page": "ready"}));
                } else if why != CANCELLED {
                    self.fail();
                }
            },
            |then| call!(view, 15, then => Com, &mut token => *mut i64),
        );
        handler(
            FAILED,
            |_, args| unsafe {
                let (args, mut kind, mut why) = (args as Com, 0, 0);
                call!(args, 3, &mut kind => *mut i32);
                if let Some(more) = other(args, &FAILED_2) {
                    call!(more, 4, &mut why => *mut i32);
                    release(more);
                }
                const MEMORY: i32 = 5;
                match kind {
                    _ if why == MEMORY => say(json!({"page": "heavy"})),
                    // The browser itself: this program is started again with a new one.
                    0 => std::process::exit(1),
                    // The page, gone or not answering. Others, like the graphics, come back by themselves.
                    1 | 2 => self.fail(),
                    _ => (),
                }
            },
            |then| call!(view, 25, then => Com, &mut token => *mut i64),
        );
        handler(
            ASKED,
            |_, args| unsafe {
                const DENY: i32 = 2;
                call!(args as Com, 7, DENY => i32);
            },
            |then| call!(view, 23, then => Com, &mut token => *mut i64),
        );
        handler(
            NEW_WINDOW,
            |_, args| unsafe {
                // It opens here: there is no other.
                let mut to: *mut u16 = null_mut();
                call!(args as Com, 6, 1 => i32);
                if call!(args as Com, 3, &mut to => *mut *mut u16) == OK && !to.is_null() {
                    call!(self.view.get(), 5, to => PCWSTR);
                    CoTaskMemFree(to.cast());
                }
            },
            |then| call!(view, 44, then => Com, &mut token => *mut i64),
        );
        self.fit();
        call!(controller, 4, 1 => i32);
        self.apply();
    }
}

/// Our look, and the user's look and script, for the page itself and not what it holds.
fn injected(o: &Value) -> String {
    format!(
        "{};if(window===window.top){{const css={},script={};\
         const go=()=>{{if(css){{const s=document.createElement('style');s.textContent=css;\
         document.documentElement.appendChild(s)}}if(script)(0,eval)(script)}};\
         document.readyState==='loading'?document.addEventListener('DOMContentLoaded',go,{{once:true}}):go()}}",
        crate::backdrop::script(o),
        json!(o["css"].as_str().unwrap_or_default()),
        json!(o["script"].as_str().unwrap_or_default())
    )
}

unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let page = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Page;
    match msg {
        WM_ERASEBKGND => 1,
        // Alt+F4 on the page puts it away, as its X does.
        WM_CLOSE => {
            say(json!({"hide": true}));
            0
        }
        WM_SETFOCUS if !page.is_null() => {
            let controller = (*page).controller.get();
            if !controller.is_null() {
                call!(controller, 12, 0 => i32);
            }
            0
        }
        WM_TIMER if !page.is_null() => {
            let page = &*page;
            if w == AGAIN {
                page.load();
            } else if page.waits.get() == 0 && !page.view.get().is_null() {
                call!(page.view.get(), 31);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

pub struct Web {
    page: &'static Page,
    placed: Option<(RECT, bool)>,
    shown: bool,
    capture: bool,
}
impl Web {
    /// None: WebView2 isn't there.
    /// `name` is this window's part of the browser it shares with the others: whether pages are dark is said of all of it.
    pub unsafe fn open(name: &str) -> Option<Self> {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let library = library()?;
        let start = GetProcAddress(library, c"CreateWebViewEnvironmentWithOptionsInternal".as_ptr().cast())?;
        type Start = unsafe extern "system" fn(bool, i32, PCWSTR, Com, Com) -> i32;
        let start: Start = std::mem::transmute(start);

        let part: String = name.chars().filter(char::is_ascii_alphanumeric).take(48).collect();
        let part: &'static [u16] = Vec::leak(wide(&format!("Window{part}")));
        let name = windows_sys::w!("Streamerz Page");
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(dispatch),
            hInstance: instance,
            lpszClassName: name,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let none = null_mut();
        let what = WS_POPUP | WS_CLIPCHILDREN;
        let hwnd = CreateWindowExW(style, name, name, what, 0, 0, 1, 1, none, none, instance, null());
        if hwnd.is_null() {
            return None;
        }
        // An empty part of the glass: what the page leaves clear is clear.
        let nothing = CreateRectRgn(0, 0, -1, -1);
        let glass = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: 1,
            hRgnBlur: nothing,
            fTransitionOnMaximized: 0,
        };
        DwmEnableBlurBehindWindow(hwnd, &glass);
        DeleteObject(nothing);
        let page: &'static Page = Box::leak(Box::new(Page {
            hwnd,
            controller: Cell::new(null_mut()),
            view: Cell::new(null_mut()),
            wanted: RefCell::default(),
            had: RefCell::default(),
            script: RefCell::default(),
            given: Cell::new(0),
            waiting: Cell::new(false),
            size: Cell::new((1, 1)),
            waits: Cell::new(0),
            locked: Cell::new(false),
        }));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, std::ptr::from_ref(page) as isize);

        // The engine wants a folder, shared by our windows so that they share one browser. Pages are private in it.
        let folder = wide(&std::env::temp_dir().join("Streamerz WebView").display().to_string());
        let first = std::ptr::from_ref(&START.0) as Com;
        let made = move |failed: usize, environment: usize| {
            let environment = environment as Com;
            if (failed as i32) < 0 || environment.is_null() {
                say(json!({"unavailable": "engine"}));
                std::process::exit(0);
            }
            control(page, environment, part);
        };
        for options in [first, null_mut()] {
            let done = handler(ENVIRONMENT_MADE, made, |then| {
                start(true, 0, folder.as_ptr(), options, then)
            });
            if done >= 0 {
                return Some(Self {
                    page,
                    placed: None,
                    shown: false,
                    capture: false,
                });
            }
        }
        None
    }
    pub fn hwnd(&self) -> HWND {
        self.page.hwnd
    }

    pub unsafe fn configure(&self, o: &Value) {
        self.page.wanted.replace(o.clone());
        self.page.apply();
    }

    /// False: Windows refuses to keep it out of captures.
    pub unsafe fn place(&mut self, at: RECT, locked: bool, capture: bool) -> bool {
        let hwnd = self.page.hwnd;
        if self.capture != capture {
            let rule = if capture { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
            if SetWindowDisplayAffinity(hwnd, rule) == 0 && capture {
                return false;
            }
            self.capture = capture;
        }
        let had = self.placed;
        if had.is_none_or(|(was, had)| {
            had != locked || (was.left, was.top, was.right, was.bottom) != (at.left, at.top, at.right, at.bottom)
        }) {
            self.placed = Some((at, locked));
            let size = (at.right - at.left, at.bottom - at.top);
            let how = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
            SetWindowPos(hwnd, null_mut(), at.left, at.top, size.0, size.1, how);
            if self.page.size.replace(size) != size {
                self.page.fit();
            }
        }
        if !std::mem::replace(&mut self.shown, true) {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        if had.is_none_or(|(_, had)| had != locked) {
            let through = if locked {
                WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE
            } else {
                0
            };
            let style = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | through;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style as isize);
            self.page.locked.set(locked);
            self.page.bars();
        }
        true
    }
    pub unsafe fn top(&self) {
        let keep = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER;
        SetWindowPos(self.page.hwnd, HWND_TOPMOST, 0, 0, 0, 0, keep);
    }

    /// Answers with the page as it is now.
    pub unsafe fn shot(&self) {
        let nothing = || say(json!({"shot": null}));
        let view = self.page.view.get();
        let mut stream: Com = null_mut();
        if view.is_null() || CreateStreamOnHGlobal(null_mut(), 1, (&mut stream as *mut Com).cast()) != OK {
            return nothing();
        }
        let done = handler(
            PICTURED,
            move |failed, _| {
                // SAFETY: the stream is ours until it is released here.
                unsafe {
                    let mut memory = null_mut();
                    let mut shot = None;
                    if failed as i32 == OK && GetHGlobalFromStream(stream, &mut memory) == OK {
                        let at = GlobalLock(memory);
                        if !at.is_null() {
                            use base64::Engine as _;
                            // The memory may be longer than the picture, which a PNG reader does not mind.
                            let png = std::slice::from_raw_parts(at.cast::<u8>(), GlobalSize(memory));
                            shot =
                                (png.len() <= 4_000_000).then(|| base64::engine::general_purpose::STANDARD.encode(png));
                            GlobalUnlock(memory);
                        }
                    }
                    release(stream);
                    say(json!({"shot": shot}));
                }
            },
            |then| call!(view, 30, 0 => i32, stream => Com, then => Com),
        );
        if done != OK {
            release(stream);
            nothing();
        }
    }
}

/// The page's own part of the engine, private when the engine can.
unsafe fn control(page: &'static Page, environment: Com, name: &'static [u16]) {
    let made = move |failed: usize, controller: usize| {
        if (failed as i32) < 0 || controller == 0 {
            // Its processes did not start: this program is started again.
            std::process::exit(1);
        }
        page.ready(controller as Com);
    };
    if let Some(better) = other(environment, &ENVIRONMENT_10) {
        let mut options: Com = null_mut();
        if call!(better, 3 + 17, &mut options => *mut Com) == OK && !options.is_null() {
            call!(options, 4, name.as_ptr() => PCWSTR);
            call!(options, 6, 1 => i32);
            let done = handler(
                CONTROLLER_MADE,
                made,
                |then| call!(better, 3 + 17 + 1, page.hwnd => HWND, options => Com, then => Com),
            );
            release(options);
            if done == OK {
                return release(better);
            }
        }
        release(better);
    }
    let done = handler(
        CONTROLLER_MADE,
        made,
        |then| call!(environment, 3, page.hwnd => HWND, then => Com),
    );
    if done != OK {
        std::process::exit(1);
    }
}

/// A problem that ends the window is told by the core, so this only says why.
pub fn missing() -> Result {
    say(json!({"unavailable": "engine"}));
    Ok(())
}
