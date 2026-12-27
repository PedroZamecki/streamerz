//! A web page in the window, drawn by the WebKitGTK of the system inside this same process: what the page draws goes
//! from the graphics card to the screen by itself, and clicks, the wheel and typing reach it as in any browser.
//! The libraries are opened only for such a window, so nothing else needs them. The page runs in WebKit's own sandboxed
//! processes, keeps nothing on the disk and has no way back to Streamerz.
use crate::pixels::Canvas;
use crate::{say, Result};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::{null, null_mut};

type Any = *mut c_void;
type Name = *const c_char;

macro_rules! library {
    ($($name:ident: fn($($arg:ty),*) $(-> $back:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Library { $($name: unsafe extern "C" fn($($arg),*) $(-> $back)?,)* new: unsafe extern "C" fn(usize, Name, ...) -> Any, set: unsafe extern "C" fn(Any, Name, ...), marshal: unsafe extern "C" fn(Any, u32, *const c_void, u32, u32, ...) -> Any, all: Any }
        impl Library {
            /// None: it isn't installed, or lacks something used here.
            fn open() -> Option<Self> {
                // SAFETY: each name is a function of these libraries with the signature written below.
                unsafe {
                    let all = [c"libwebkit2gtk-4.1.so.0", c"libwebkit2gtk-4.0.so.37"].into_iter()
                        .map(|name| libc::dlopen(name.as_ptr(), libc::RTLD_LAZY)).find(|all| !all.is_null())?;
                    let find = |name: &CStr| Some(libc::dlsym(all, name.as_ptr())).filter(|at| !at.is_null());
                    Some(Self {
                        $($name: std::mem::transmute::<Any, unsafe extern "C" fn($($arg),*) $(-> $back)?>(
                            find(CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes()).ok()?)?),)*
                        new: std::mem::transmute::<Any, unsafe extern "C" fn(usize, Name, ...) -> Any>(find(c"g_object_new")?),
                        set: std::mem::transmute::<Any, unsafe extern "C" fn(Any, Name, ...)>(find(c"g_object_set")?),
                        marshal: std::mem::transmute::<Any, unsafe extern "C" fn(Any, u32, *const c_void, u32, u32, ...) -> Any>(find(c"wl_proxy_marshal_flags")?),
                        all,
                    })
                }
            }
        }
    };
}
library! {
    gdk_set_allowed_backends: fn(Name);
    gst_init_check: fn(Any, Any, Any) -> c_int;
    gst_element_factory_find: fn(Name) -> Any;
    gst_object_unref: fn(Any);
    webkit_settings_set_enable_webaudio: fn(Any, c_int);
    webkit_settings_set_enable_media: fn(Any, c_int);
    gtk_settings_get_default: fn() -> Any;
    webkit_web_view_run_javascript: fn(Any, Name, Any, Any, Any);
    gtk_init_check: fn(Any, Any) -> c_int;
    gtk_window_new: fn(c_int) -> Any;
    gtk_window_move: fn(Any, c_int, c_int);
    gtk_window_resize: fn(Any, c_int, c_int);
    gtk_window_set_decorated: fn(Any, c_int);
    gtk_widget_set_app_paintable: fn(Any, c_int);
    gtk_widget_get_screen: fn(Any) -> Any;
    gdk_screen_get_rgba_visual: fn(Any) -> Any;
    gtk_widget_set_visual: fn(Any, Any);
    gtk_widget_realize: fn(Any);
    gtk_widget_get_window: fn(Any) -> Any;
    gtk_widget_show_all: fn(Any);
    gtk_widget_queue_draw: fn(Any);
    gtk_window_set_focus: fn(Any, Any);
    gtk_container_add: fn(Any, Any);
    gdk_display_get_default: fn() -> Any;
    gdk_display_sync: fn(Any);
    gdk_wayland_display_get_wl_display: fn(Any) -> Any;
    gdk_wayland_window_set_use_custom_surface: fn(Any);
    gdk_wayland_window_get_wl_surface: fn(Any) -> Any;
    gdk_x11_window_get_xid: fn(Any) -> libc::c_ulong;
    wl_proxy_set_user_data: fn(Any, Any);
    g_signal_connect_data: fn(Any, Name, *const c_void, Any, Any, c_int) -> libc::c_ulong;
    g_timeout_add_seconds: fn(u32, unsafe extern "C" fn(Any) -> c_int, Any) -> u32;
    g_source_remove: fn(u32) -> c_int;
    g_main_context_default: fn() -> Any;
    g_main_context_acquire: fn(Any) -> c_int;
    g_main_context_prepare: fn(Any, *mut c_int) -> c_int;
    g_main_context_query: fn(Any, c_int, *mut c_int, *mut libc::pollfd, c_int) -> c_int;
    g_main_context_check: fn(Any, c_int, *mut libc::pollfd, c_int) -> c_int;
    g_main_context_dispatch: fn(Any);
    cairo_surface_destroy: fn(Any);
    cairo_image_surface_get_data: fn(Any) -> *const u8;
    cairo_image_surface_get_width: fn(Any) -> c_int;
    cairo_image_surface_get_height: fn(Any) -> c_int;
    cairo_image_surface_get_stride: fn(Any) -> c_int;
    webkit_web_view_get_type: fn() -> usize;
    webkit_web_context_get_type: fn() -> usize;
    webkit_web_context_set_sandbox_enabled: fn(Any, c_int);
    webkit_web_context_set_cache_model: fn(Any, c_int);
    webkit_website_data_manager_new_ephemeral: fn() -> Any;
    webkit_website_data_manager_set_memory_pressure_settings: fn(Any);
    webkit_memory_pressure_settings_new: fn() -> Any;
    webkit_memory_pressure_settings_set_memory_limit: fn(Any, u32);
    webkit_memory_pressure_settings_set_kill_threshold: fn(Any, f64);
    webkit_website_policies_get_type: fn() -> usize;
    webkit_user_content_manager_new: fn() -> Any;
    webkit_user_content_manager_remove_all_style_sheets: fn(Any);
    webkit_user_content_manager_remove_all_scripts: fn(Any);
    webkit_user_content_manager_add_style_sheet: fn(Any, Any);
    webkit_user_content_manager_add_script: fn(Any, Any);
    webkit_user_style_sheet_new: fn(Name, c_int, c_int, Any, Any) -> Any;
    webkit_user_script_new: fn(Name, c_int, c_int, Any, Any) -> Any;
    webkit_web_view_get_settings: fn(Any) -> Any;
    webkit_settings_set_hardware_acceleration_policy: fn(Any, c_int);
    webkit_web_view_set_background_color: fn(Any, *const [f64; 4]);
    webkit_web_view_set_zoom_level: fn(Any, f64);
    webkit_web_view_set_is_muted: fn(Any, c_int);
    webkit_web_view_load_uri: fn(Any, Name);
    webkit_web_view_reload: fn(Any);
    webkit_web_view_get_snapshot: fn(Any, c_int, c_int, Any, unsafe extern "C" fn(Any, Any, Any), Any);
    webkit_web_view_get_snapshot_finish: fn(Any, Any, Any) -> Any;
    webkit_web_view_get_is_web_process_responsive: fn(Any) -> c_int;
    webkit_web_view_terminate_web_process: fn(Any);
    webkit_permission_request_deny: fn(Any);
    webkit_navigation_policy_decision_get_navigation_action: fn(Any) -> Any;
    webkit_navigation_action_get_request: fn(Any) -> Any;
    webkit_uri_request_get_uri: fn(Any) -> Name;
    webkit_policy_decision_ignore: fn(Any);
}

const FINISHED: c_int = 3;
const HEAVY: c_int = 1;
const NEW_WINDOW: c_int = 1;
/// Of one page, in MB. A page that wants more is stopped, and that is told.
const MOST: u32 = 512;

/// For a WebKit that can play nothing: a page is told so when it tries, as by a browser without the sound's format.
/// `new Audio` is the one thing that starts the player whatever the settings say.
const SILENT: &CStr = c"(() => {
    const none = {
        play() { this.dispatchEvent(new Event('error')); return Promise.reject(new DOMException('', 'NotSupportedError')); },
        pause() {}, load() {}, canPlayType: () => '',
    };
    Object.assign(HTMLUnknownElement.prototype, none);
    window.Audio = function (src) {
        const audio = document.createElement('audio');
        if (src) audio.src = src;
        return audio;
    };
})()";

/// What WebKit calls back into. It lives as long as the process.
struct Page {
    library: Library,
    view: Any,
    url: RefCell<CString>,
    /// Whether pages can play sound and video.
    plays: bool,
    /// The page of now ended in an error, which WebKit follows with "finished".
    broken: Cell<bool>,
    waits: Cell<u32>,
    retry: Cell<u32>,
    pressed: Cell<bool>,
    painted: Cell<bool>,
    pending_shape: Cell<bool>,
    shape: Cell<Option<Canvas>>,
}
impl Page {
    fn load(&self) {
        self.broken.set(false);
        self.stop_retry();
        // SAFETY: the view lives as long as this.
        unsafe { (self.library.webkit_web_view_load_uri)(self.view, self.url.borrow().as_ptr()) }
    }
    fn stop_retry(&self) {
        let id = self.retry.take();
        if id != 0 {
            // SAFETY: a timer made in `fail`, which sets it back to zero when it ends by itself.
            unsafe { (self.library.g_source_remove)(id) };
        }
    }
    /// Tried again by itself with growing waits, and said once it happens again: the first time may be our own server
    /// or the network still on its way.
    fn fail(&self) {
        self.stop_retry();
        self.broken.set(true);
        let tries = self.waits.get();
        if tries == 1 {
            say(json!({"page": "failed"}));
        }
        let wait = 1 << tries.min(6);
        self.waits.set(tries + 1);
        // SAFETY: `self` is never freed.
        let id = unsafe { (self.library.g_timeout_add_seconds)(wait, again, std::ptr::from_ref(self) as Any) };
        self.retry.set(id);
    }
}

unsafe extern "C" fn again(page: Any) -> c_int {
    let page = &*(page as *const Page);
    page.retry.set(0);
    page.load();
    0
}
unsafe extern "C" fn reload(page: Any) -> c_int {
    let page = &*(page as *const Page);
    if !page.broken.get() {
        (page.library.webkit_web_view_reload)(page.view);
    }
    1
}
unsafe extern "C" fn changed(_: Any, stage: c_int, page: Any) {
    let page = &*(page as *const Page);
    if stage == FINISHED && !page.broken.get() {
        page.waits.set(0);
        say(json!({"page": "ready"}));
    }
}
unsafe extern "C" fn failed(_: Any, _: c_int, _: Name, error: Any, page: Any) -> c_int {
    // A page that goes elsewhere while it loads cancels its first request: `GError` is a domain and a code.
    // One that turns out to be a file to keep leaves the page as it was.
    const CANCELLED: [c_int; 2] = [302, 102];
    if !CANCELLED.contains(&*(error as *const c_int).add(1)) {
        (*(page as *const Page)).fail();
    }
    1
}
unsafe extern "C" fn ended(_: Any, why: c_int, page: Any) {
    if why != HEAVY {
        (*(page as *const Page)).fail();
    } else {
        // Too much memory: the same page would do it again. The user decides.
        say(json!({"page": "heavy"}));
    }
}
/// It stopped answering: ended here, it comes back like one that crashed.
unsafe extern "C" fn stuck(view: Any, _: Any, page: Any) {
    let l = &(*(page as *const Page)).library;
    if (l.webkit_web_view_get_is_web_process_responsive)(view) == 0 {
        (l.webkit_web_view_terminate_web_process)(view);
    }
}
unsafe extern "C" fn denied(_: Any, request: Any, page: Any) -> c_int {
    ((*(page as *const Page)).library.webkit_permission_request_deny)(request);
    1
}
unsafe extern "C" fn no_menu(_: Any, _: Any, _: Any, _: Any, _: Any) -> c_int {
    1
}
/// A link that wants a new window opens here: there is no other.
unsafe extern "C" fn decide(_: Any, decision: Any, kind: c_int, page: Any) -> c_int {
    if kind != NEW_WINDOW {
        return 0;
    }
    let (page, l) = (&*(page as *const Page), &(*(page as *const Page)).library);
    let action = (l.webkit_navigation_policy_decision_get_navigation_action)(decision);
    let to = (l.webkit_uri_request_get_uri)((l.webkit_navigation_action_get_request)(action));
    (l.webkit_policy_decision_ignore)(decision);
    if !to.is_null() {
        (l.webkit_web_view_load_uri)(page.view, to);
    }
    1
}
unsafe extern "C" fn press(_: Any, _: Any, page: Any) -> c_int {
    (*(page as *const Page)).pressed.set(true);
    0
}
unsafe extern "C" fn painted(_: Any, _: Any, page: Any) -> c_int {
    (*(page as *const Page)).painted.set(true);
    0
}
unsafe extern "C" fn shaped(view: Any, result: Any, page: Any) {
    let state = &*(page as *const Page);
    state.pending_shape.set(false);
    state.shape.set(snapshot(view, result, page));
}
unsafe extern "C" fn pictured(view: Any, result: Any, page: Any) {
    let shot = snapshot(view, result, page).as_ref().and_then(crate::paint::encoded);
    say(json!({"shot": shot}));
}
unsafe fn snapshot(view: Any, result: Any, page: Any) -> Option<Canvas> {
    let l = &(*(page as *const Page)).library;
    let surface = (l.webkit_web_view_get_snapshot_finish)(view, result, null_mut());
    let mut shot = None;
    if !surface.is_null() {
        let (w, h) = (
            (l.cairo_image_surface_get_width)(surface),
            (l.cairo_image_surface_get_height)(surface),
        );
        let (data, stride) = (
            (l.cairo_image_surface_get_data)(surface),
            (l.cairo_image_surface_get_stride)(surface) as usize,
        );
        if !data.is_null() && w > 0 && h > 0 {
            let mut canvas = Canvas::new(w, h);
            for (y, row) in canvas.px.chunks_exact_mut(w as usize * 4).enumerate() {
                row.copy_from_slice(std::slice::from_raw_parts(data.add(y * stride), row.len()));
            }
            shot = Some(canvas);
        }
        (l.cairo_surface_destroy)(surface);
    }
    shot
}

pub struct Web {
    page: &'static Page,
    window: Any,
    content: Any,
    context: Any,
    timer: u32,
    had: Value,
    size: (i32, i32),
    /// Of the screen, where the engine does not know it.
    scale: f32,
    shown: bool,
    fds: Vec<libc::pollfd>,
}

impl Web {
    /// Opens the engine for this kind of display. None: it isn't there.
    pub fn open(backend: &CStr) -> Option<Self> {
        let l = Library::open()?;
        // SAFETY: everything of GTK is used from this thread only, in the order it asks for.
        unsafe {
            (l.gdk_set_allowed_backends)(backend.as_ptr());
            if (l.gtk_init_check)(null_mut(), null_mut()) == 0 {
                return None;
            }
            let pressure = (l.webkit_memory_pressure_settings_new)();
            (l.webkit_memory_pressure_settings_set_memory_limit)(pressure, MOST);
            (l.webkit_memory_pressure_settings_set_kill_threshold)(pressure, 1.);
            (l.webkit_website_data_manager_set_memory_pressure_settings)(pressure);
            let nothing: Name = null();
            let web = (l.new)(
                (l.webkit_web_context_get_type)(),
                c"website-data-manager".as_ptr(),
                (l.webkit_website_data_manager_new_ephemeral)(),
                c"memory-pressure-settings".as_ptr(),
                pressure,
                nothing,
            );
            (l.webkit_web_context_set_sandbox_enabled)(web, 1);
            // One page, seen once: nothing is worth keeping for the way back.
            (l.webkit_web_context_set_cache_model)(web, 0);
            let content = (l.webkit_user_content_manager_new)();
            // An overlay plays its sounds with nobody there to click.
            let policies = (l.new)(
                (l.webkit_website_policies_get_type)(),
                c"autoplay".as_ptr(),
                0 as c_int,
                nothing,
            );
            let view = (l.new)(
                (l.webkit_web_view_get_type)(),
                c"web-context".as_ptr(),
                web,
                c"user-content-manager".as_ptr(),
                content,
                c"website-policies".as_ptr(),
                policies,
                nothing,
            );
            let settings = (l.webkit_web_view_get_settings)(view);
            // WebKit plays everything through this one part of GStreamer, muted or not, and has no other way: without it
            // a page with any video or sound stops for ever. Better a page without them.
            let sink = if (l.gst_init_check)(null_mut(), null_mut(), null_mut()) != 0 {
                (l.gst_element_factory_find)(c"autoaudiosink".as_ptr())
            } else {
                null_mut()
            };
            let plays = !sink.is_null();
            if !plays {
                (l.webkit_settings_set_enable_webaudio)(settings, 0);
                (l.webkit_settings_set_enable_media)(settings, 0);
                say(json!({"media": false}));
            } else {
                (l.gst_object_unref)(sink);
            }
            (l.webkit_settings_set_hardware_acceleration_policy)(settings, policy());
            (l.set)(
                settings,
                c"enable-page-cache".as_ptr(),
                0 as c_int,
                c"enable-back-forward-navigation-gestures".as_ptr(),
                0 as c_int,
                nothing,
            );
            let window = (l.gtk_window_new)(c_int::from(backend == c"x11"));
            (l.gtk_window_set_decorated)(window, 0);
            (l.gtk_widget_set_app_paintable)(window, 1);
            let visual = (l.gdk_screen_get_rgba_visual)((l.gtk_widget_get_screen)(window));
            if !visual.is_null() {
                (l.gtk_widget_set_visual)(window, visual);
            }
            (l.gtk_container_add)(window, view);
            let page: &'static Page = Box::leak(Box::new(Page {
                library: l,
                view,
                url: RefCell::default(),
                plays,
                broken: Cell::new(false),
                waits: Cell::new(0),
                retry: Cell::new(0),
                pressed: Cell::new(false),
                painted: Cell::new(true),
                pending_shape: Cell::new(false),
                shape: Cell::new(None),
            }));
            let l = &page.library;
            for (signal, call) in [
                (c"load-changed", changed as *const c_void),
                (c"load-failed", failed as *const c_void),
                (c"web-process-terminated", ended as *const c_void),
                (c"notify::is-web-process-responsive", stuck as *const c_void),
                (c"permission-request", denied as *const c_void),
                (c"context-menu", no_menu as *const c_void),
                (c"decide-policy", decide as *const c_void),
                (c"button-press-event", press as *const c_void),
            ] {
                let data = std::ptr::from_ref(page) as Any;
                (l.g_signal_connect_data)(view, signal.as_ptr(), call, data, null_mut(), 0);
            }
            if backend == c"x11" {
                (l.g_signal_connect_data)(
                    view,
                    c"draw".as_ptr(),
                    painted as *const c_void,
                    std::ptr::from_ref(page) as Any,
                    null_mut(),
                    0,
                );
            }
            let context = (l.g_main_context_default)();
            (l.g_main_context_acquire)(context);
            Some(Self {
                page,
                window,
                content,
                context,
                timer: 0,
                had: Value::Null,
                size: (0, 0),
                scale: 1.,
                shown: false,
                fds: Vec::new(),
            })
        }
    }

    pub fn display(&self) -> *mut c_void {
        let l = &self.page.library;
        // SAFETY: GTK has a Wayland display: it was opened with that backend.
        unsafe { (l.gdk_wayland_display_get_wl_display)((l.gdk_display_get_default)()) }
    }

    /// The page's surface, which has no place of its own until it is given one.
    pub fn surface(&self) -> *mut c_void {
        let l = &self.page.library;
        // SAFETY: as above. The surface is made here, and GTK is told not to make a window of it.
        unsafe {
            (l.gtk_widget_realize)(self.window);
            let window = (l.gtk_widget_get_window)(self.window);
            (l.gdk_wayland_window_set_use_custom_surface)(window);
            (l.gdk_wayland_window_get_wl_surface)(window)
        }
    }
    /// A surface for something else on the same connection. GTK hears of every surface the pointer or the keyboard
    /// goes to and looks for its own window behind it: there is none, or with `keys` it is the page.
    pub fn other(&self, compositor: *mut c_void, version: u32, keys: bool) -> *mut c_void {
        let l = &self.page.library;
        // SAFETY: the compositor is alive, and this is its `create_surface`.
        unsafe {
            let kind = libc::dlsym(l.all, c"wl_surface_interface".as_ptr());
            let nothing: Any = null_mut();
            let surface = (l.marshal)(compositor, 0, kind, version, 0, nothing);
            let window = if keys {
                (l.gtk_widget_get_window)(self.window)
            } else {
                nothing
            };
            (l.wl_proxy_set_user_data)(surface, window);
            surface
        }
    }
    pub fn xid(&self) -> u32 {
        let l = &self.page.library;
        // SAFETY: GTK was opened on X11. The server has to know the window before another connection names it.
        unsafe {
            (l.gtk_widget_realize)(self.window);
            let id = (l.gdk_x11_window_get_xid)((l.gtk_widget_get_window)(self.window));
            (l.gdk_display_sync)((l.gdk_display_get_default)());
            id as u32
        }
    }

    fn zoom(&self) {
        let zoom = self.had["zoom"].as_f64().unwrap_or(100.) / 100. * f64::from(self.scale);
        // SAFETY: the view is alive.
        unsafe { (self.page.library.webkit_web_view_set_zoom_level)(self.page.view, zoom) }
    }

    /// The size in points, and on X11 how far down in the window it is and the scale of the screen.
    pub fn place(&mut self, size: (i32, i32), top: Option<i32>, scale: f32) {
        if self.scale != scale {
            self.scale = scale;
            self.zoom();
        }
        let l = &self.page.library;
        // SAFETY: the window is alive.
        unsafe {
            if self.size != size {
                self.size = size;
                (l.gtk_window_resize)(self.window, size.0.max(1), size.1.max(1));
            }
            if let Some(top) = top {
                self.page.painted.set(true);
                (l.gtk_window_move)(self.window, 0, top);
            }
            if !std::mem::replace(&mut self.shown, true) {
                (l.gtk_widget_show_all)(self.window);
            }
        }
    }
    /// Whether the page may have the keyboard. Without it no text cursor blinks in it, which would cost for ever.
    pub fn keys(&self, on: bool) {
        let l = &self.page.library;
        // SAFETY: the window is alive.
        unsafe { (l.gtk_window_set_focus)(self.window, if on { self.page.view } else { null_mut() }) }
    }
    /// The surface was put somewhere else, and has to be given its picture again.
    pub fn redraw(&self) {
        // SAFETY: the window is alive.
        unsafe { (self.page.library.gtk_widget_queue_draw)(self.window) }
    }
    /// The user pressed a button on the page since the last call.
    pub fn pressed(&self) -> bool {
        self.page.pressed.take()
    }

    pub fn configure(&mut self, o: &Value) -> Result {
        if self.had == *o {
            return Ok(());
        }
        let (page, l) = (self.page, &self.page.library);
        let on = |key: &str| o[key] == true;
        let text = |key: &str| CString::new(o[key].as_str().unwrap_or_default());
        // Before the page, not after it: only a change of these loads it again.
        let same = ["url", "css", "script"].iter().all(|key| self.had[*key] == o[*key]);
        // SAFETY: WebKit copies every text it is given.
        unsafe {
            if self.had["transparent"] != o["transparent"] {
                (l.set)(
                    (l.gtk_settings_get_default)(),
                    c"gtk-application-prefer-dark-theme".as_ptr(),
                    c_int::from(on("transparent")),
                    null::<c_char>(),
                );
            }
            (l.webkit_web_view_set_is_muted)(page.view, c_int::from(on("muted")));
            let back = if on("transparent") { [0.; 4] } else { [1.; 4] };
            (l.webkit_web_view_set_background_color)(page.view, &back);
            if self.timer != 0 {
                (l.g_source_remove)(self.timer);
            }
            let every = o["reloadSeconds"].as_u64().unwrap_or(0) as u32;
            self.timer = if every > 0 {
                (l.g_timeout_add_seconds)(every, reload, std::ptr::from_ref(page) as Any)
            } else {
                0
            };
            if !same || crate::backdrop::changed(&self.had, o) {
                let nothing = null_mut();
                let backdrop = CString::new(crate::backdrop::script(o))?;
                (l.webkit_user_content_manager_remove_all_scripts)(self.content);
                let script = text("script")?;
                // Whether it is only for the page itself and not what it holds, and only at its end.
                for (source, top, end) in [(SILENT, 0, 0), (&backdrop, 1, 0), (&script, 1, 1)] {
                    if source.is_empty() || (page.plays && top == 0) {
                        continue;
                    }
                    let script = (l.webkit_user_script_new)(source.as_ptr(), top, end, nothing, nothing);
                    (l.webkit_user_content_manager_add_script)(self.content, script);
                }
                if same {
                    (l.webkit_web_view_run_javascript)(page.view, backdrop.as_ptr(), nothing, nothing, nothing);
                }
            }
            if !same {
                (l.webkit_user_content_manager_remove_all_style_sheets)(self.content);
                let css = text("css")?;
                if !css.is_empty() {
                    let sheet = (l.webkit_user_style_sheet_new)(css.as_ptr(), 1, 0, null_mut(), null_mut());
                    (l.webkit_user_content_manager_add_style_sheet)(self.content, sheet);
                }
            }
        }
        self.had = o.clone();
        self.zoom();
        if !same {
            page.url.replace(text("url")?);
            page.waits.set(0);
            page.load();
        }
        Ok(())
    }

    pub fn transparent(&self) -> bool {
        self.had["transparent"] == true
    }

    /// Only on X11 without a compositor. Ask once per paint, coalescing any
    /// changes while the engine is answering. No snapshots while the page is still.
    pub fn shape(&self) -> Option<Canvas> {
        let page = self.page;
        if !page.pending_shape.get() && page.painted.take() {
            page.pending_shape.set(true);
            // SAFETY: like shot, but only the local X11 window receives this answer.
            unsafe {
                let data = std::ptr::from_ref(page) as Any;
                (page.library.webkit_web_view_get_snapshot)(page.view, 0, 2, null_mut(), shaped, data);
            }
        }
        page.shape.take()
    }

    /// Answers with the page as it is now, once WebKit has it.
    pub fn shot(&self) {
        let (page, l) = (self.page, &self.page.library);
        // SAFETY: the page is never freed, so it is there for the answer.
        unsafe {
            let data = std::ptr::from_ref(page) as Any;
            (l.webkit_web_view_get_snapshot)(page.view, 0, 2, null_mut(), pictured, data);
        }
    }

    /// `poll`, with what GTK and WebKit wait for in it too, and their work done after it.
    pub fn poll(&mut self, own: &mut [libc::pollfd], timeout: c_int) -> c_int {
        let l = &self.page.library;
        // SAFETY: the steps of a main loop as GLib asks for them, on the thread that holds the context.
        unsafe {
            let (mut first, mut theirs) = (0, -1);
            (l.g_main_context_prepare)(self.context, &mut first);
            let none = libc::pollfd {
                fd: -1,
                events: 0,
                revents: 0,
            };
            self.fds.clear();
            self.fds.extend_from_slice(own);
            let count = loop {
                let room = (self.fds.len() - own.len()) as c_int;
                let at = self.fds.as_mut_ptr().add(own.len());
                let count = (l.g_main_context_query)(self.context, first, &mut theirs, at, room);
                if count <= room {
                    break count as usize;
                }
                self.fds.resize(own.len() + count as usize, none);
            };
            let least = match (timeout, theirs) {
                (-1, other) | (other, -1) => other,
                (a, b) => a.min(b),
            };
            let long = own.len() + count;
            let done = libc::poll(self.fds.as_mut_ptr(), long as libc::nfds_t, least);
            own.copy_from_slice(&self.fds[..own.len()]);
            let error = (done < 0).then(std::io::Error::last_os_error);
            let at = self.fds.as_mut_ptr().add(own.len());
            if (l.g_main_context_check)(self.context, first, at, count as c_int) != 0 {
                (l.g_main_context_dispatch)(self.context);
            }
            if let Some(code) = error.and_then(|error| error.raw_os_error()) {
                *libc::__errno_location() = code;
            }
            done
        }
    }
}

/// Drawn by the graphics card unless told otherwise, for measuring.
fn policy() -> c_int {
    #[cfg(feature = "test-support")]
    if let Some(n) = std::env::var("STREAMERZ_WEB_POLICY").ok().and_then(|n| n.parse().ok()) {
        return n;
    }
    1
}
