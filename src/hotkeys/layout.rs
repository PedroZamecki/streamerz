//! What the keyboard's layout prints on each key, so a shortcut is always the key a person sees.
//!
//! A code means one thing on each system, as it always has:
//! - On Windows a punctuation code is a virtual key, as in Streamer.bot: 47 is VK_OEM_2, "/" on a US keyboard and
//!   ";" on a Brazilian one. The code stays and the name follows the layout.
//! - On Linux it is the sign itself: 47 is "/", wherever the layout has it.
//!
//! Signs without a code of SharpHook's (ç, dead accents, other alphabets) get one from their X keysym, in a range
//! SharpHook leaves free and small enough for its 16 bits.
use super::Key;

const SIGNS: std::ops::Range<i64> = 0x1000..0x3000;

/// The code of a keysym: the old ones (Latin, Cyrillic, Greek...) and the 0xf000 page (dead accents, keypad).
#[cfg_attr(windows, allow(dead_code))]
fn code_of(sym: u32) -> Option<i64> {
    matches!(sym, 0x20..0x1000 | 0xf000..0x1_0000).then(|| SIGNS.start + i64::from(sym & 0x1fff))
}

fn sym_of(code: i64) -> Option<u32> {
    let low = SIGNS.contains(&code).then(|| (code - SIGNS.start) as u32)?;
    Some(if low < 0x1000 { low } else { 0xe000 | low })
}

/// The sign a keysym prints. A dead key prints its accent.
fn char_of(sym: u32) -> Option<char> {
    const DEAD: [char; 13] = ['`', '´', '^', '~', '¯', '˘', '˙', '¨', '˚', '˝', 'ˇ', '¸', '˛'];
    match sym {
        0x21..=0x7e | 0xa1..=0xff => char::from_u32(sym),
        0xfe50..=0xfe5c => Some(DEAD[(sym - 0xfe50) as usize]),
        #[cfg(not(windows))]
        _ => char::from_u32(xkbcommon::xkb::keysym_to_utf32(sym.into())).filter(|c| !c.is_control() && *c > ' '),
        #[cfg(windows)]
        _ => None,
    }
}

/// A key's name from its sign: capitals, as printed on it.
fn shown(sign: char) -> String {
    let mut upper = sign.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(one), None) => one.to_string(),
        _ => sign.to_string(),
    }
}

/// The key of a code made from a keysym.
fn signed(code: i64) -> Option<Key> {
    let sym = sym_of(code)?;
    let name = shown(char_of(sym)?);
    Some(Key {
        code,
        name: if (0xff80..0xffbe).contains(&sym) {
            format!("Num {name}")
        } else {
            name
        },
        #[cfg(not(windows))]
        keysym: xkbcommon::xkb::keysym_get_name(sym.into()),
        #[cfg(windows)]
        keysym: String::new(),
        vk: 0,
        evdev: 0,
    })
}

/// The key of a code, named as on this keyboard.
pub fn by_code(code: i64) -> Option<Key> {
    let known = super::keys().iter().find(|k| k.code == code).cloned();
    let key = known.or_else(|| signed(code))?;
    #[cfg(windows)]
    return Some(windows::local(key, &windows::sign));
    #[cfg(not(windows))]
    Some(linux::local(key))
}

/// The keys to choose from on this keyboard, with the saved one even when it isn't there.
pub fn offered(saved: i64) -> Vec<Key> {
    #[cfg(windows)]
    let mut list = windows::offered(&windows::sign);
    #[cfg(not(windows))]
    let mut list = linux::offered(linux::current(FORM).as_deref());
    if !list.iter().any(|k| k.code == saved) {
        list.extend(by_code(saved));
    }
    order(&mut list);
    // A keyboard can have one sign twice: "\" on a US layout, beside Enter and beside Shift.
    for at in 1..list.len() {
        if list[..at].iter().any(|k| k.name == list[at].name) {
            list[at].name += " (2)";
        }
    }
    list
}

/// Single signs first and the keypad last: searching "/" or "1" must offer the main keyboard's key
/// before "Play/Pause" or "Num /".
fn order(list: &mut [Key]) {
    list.sort_by_key(|k| (k.name.starts_with("Num "), k.name.chars().count() > 1));
}

/// The key Keyboard Press names: as this keyboard shows it, or by its keysym.
pub fn by_name(name: &str) -> Option<Key> {
    let list = offered(0);
    let find = |name: &str| list.iter().find(|k| k.name.eq_ignore_ascii_case(name)).cloned();
    find(name).or_else(|| {
        let same = |k: &&Key| !name.is_empty() && k.keysym.eq_ignore_ascii_case(name);
        let known = super::keys().iter().find(same)?;
        match known.punctuation() {
            true => find(&known.name),
            false => Some(known.clone()),
        }
    })
}

impl Key {
    /// A key whose place depends on the layout.
    fn punctuation(&self) -> bool {
        self.keysym == "KP_Decimal" || self.sign().is_some_and(|c| c.is_ascii_punctuation())
    }

    /// The sign a key of the table stands for.
    fn sign(&self) -> Option<char> {
        let mut name = self.name.chars();
        name.next()
            .filter(|_| name.as_str().is_empty())
            .map(|c| c.to_ascii_lowercase())
    }
}

/// Windows' names. The layout comes as a function, so a Brazilian one can be tried anywhere.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod windows {
    use super::{shown, Key};

    /// The keys whose sign depends on the layout: VK_OEM_1 to VK_OEM_102, with VK_ABNT_C1 and VK_ABNT_C2 between.
    pub const OEM: std::ops::RangeInclusive<u16> = 0xba..=0xe2;
    const DECIMAL: u16 = 0x6e;
    const ABNT_C2: u16 = 0xc2;

    pub(super) fn local(mut key: Key, sign: &dyn Fn(u16) -> Option<char>) -> Key {
        if key.vk == 0 {
            // Saved on Linux by its sign: the key that prints it here.
            let here = offered(sign).into_iter().find(|k| k.name == key.name);
            key.vk = here.map_or(0, |k| k.vk);
        } else if let Some(c) = (OEM.contains(&key.vk) || key.vk == DECIMAL)
            .then(|| sign(key.vk))
            .flatten()
        {
            key.name = match key.vk {
                DECIMAL | ABNT_C2 => format!("Num {}", shown(c)),
                _ => shown(c),
            };
        }
        key
    }

    pub(super) fn offered(sign: &dyn Fn(u16) -> Option<char>) -> Vec<Key> {
        let there = |k: &&Key| !OEM.contains(&k.vk) || sign(k.vk).is_some();
        let keys = super::super::keys().iter().filter(there);
        keys.map(|k| local(k.clone(), sign)).collect()
    }

    /// The tests' keyboard is a US one, wherever they run.
    #[cfg(all(windows, test))]
    pub fn sign(vk: u16) -> Option<char> {
        Some(match vk {
            0x6e => '.',
            0xba..=0xc0 => b";=,-./`"[usize::from(vk - 0xba)].into(),
            0xdb..=0xde => b"[\\]'"[usize::from(vk - 0xdb)].into(),
            0xe2 => '\\',
            _ => return None,
        })
    }

    /// What a virtual key prints on the layout of the window in front: the form's, when it asks. The recorder
    /// reads it the same way (`patches/gpui-pre-windows`, `parse_normal_key`).
    #[cfg(all(windows, not(test)))]
    pub fn sign(vk: u16) -> Option<char> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        // SAFETY: plain questions. A window that is gone gives thread 0, which is this one.
        let layout = unsafe {
            let thread = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
            let layout = GetKeyboardLayout(thread);
            if layout.is_null() {
                GetKeyboardLayout(0)
            } else {
                layout
            }
        };
        sign_on(vk, layout)
    }

    #[cfg(windows)]
    pub(super) fn sign_on(vk: u16, layout: windows_sys::Win32::UI::Input::KeyboardAndMouse::HKL) -> Option<char> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyExW, MAPVK_VK_TO_CHAR};
        // SAFETY: a plain question about a layout, null for this thread's.
        let c = unsafe { MapVirtualKeyExW(vk.into(), MAPVK_VK_TO_CHAR, layout) };
        // The top bit marks a dead key.
        char::from_u32(c & 0xffff).filter(|c| !c.is_control())
    }
}

/// How old what is known of the layout may be, in seconds: for a form, and for a key press read from a device.
#[cfg(not(windows))]
const FORM: u64 = 1;
#[cfg(not(windows))]
const PRESS: u64 = 10;

#[cfg(not(windows))]
pub use linux::{evdev_is, Layout};

#[cfg(not(windows))]
mod linux {
    use super::*;
    use std::sync::Arc;
    use xkbcommon::xkb;

    /// The keyboard's layouts, each the evdev code and the sign of its keys, the one in use first.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Layout(pub Vec<Vec<(u16, u32)>>);

    impl Layout {
        /// From the sign at a key (its X code, 8 over evdev's), layout and level.
        pub fn read(count: u32, sign: impl Fn(u32, u32, u32) -> u32) -> Self {
            let sign = &sign;
            let keys = |group| {
                (8..256u32).filter_map(move |key| {
                    let (first, second) = (sign(key, group, 0), sign(key, group, 1));
                    // As the recorder reads it (`patches/gpui-pre-linux`, `keystroke_from_xkb`): the keypad's
                    // digits, and some layouts' number row, are on the second level.
                    let up = second != 0 && ((0xff80..0xffbe).contains(&first) || matches!(second, 0x30..=0x39));
                    let sym = if up { second } else { first };
                    (sym != 0).then_some((key as u16 - 8, sym))
                })
            };
            Self((0..count).map(|group| keys(group).collect()).collect())
        }

        pub fn from_keymap(map: &xkb::Keymap) -> Self {
            Self::read(map.num_layouts(), |key, group, level| {
                match map.key_get_syms_by_level(key.into(), group, level) {
                    [one] => one.raw(),
                    _ => 0,
                }
            })
        }

        /// Every key that prints a sign: on the layout in use, else on the first that has it.
        pub fn find(&self, sym: u32) -> Vec<u16> {
            let on = |keys: &Vec<(u16, u32)>| -> Vec<u16> {
                let same = keys.iter().filter(|(_, s)| *s == sym);
                same.map(|(key, _)| *key).collect()
            };
            self.0.iter().map(on).find(|keys| !keys.is_empty()).unwrap_or_default()
        }

        /// The keys of a shortcut's key, by its keysym's name.
        pub fn places(&self, key: &Key) -> Vec<u16> {
            let places = self.find(xkb::keysym_from_name(&key.keysym, xkb::KEYSYM_NO_FLAGS).raw());
            // An international US layout keeps these two on their keys as dead accents.
            match key.keysym.as_str() {
                "apostrophe" if places.is_empty() => self.find(0xfe51),
                "grave" if places.is_empty() => self.find(0xfe50),
                _ => places,
            }
        }

        fn at(&self, evdev: u16) -> Option<u32> {
            self.0
                .iter()
                .find_map(|keys| Some(keys.iter().find(|(key, _)| *key == evdev)?.1))
        }
    }

    /// A key known by its place alone (saved on Windows) becomes the sign printed there.
    pub(super) fn local(mut key: Key) -> Key {
        if key.keysym.is_empty() && key.evdev != 0 {
            let sym = current(PRESS).and_then(|layout| layout.at(key.evdev));
            if let Some(here) = sym.and_then(code_of).and_then(signed) {
                (key.name, key.keysym) = (here.name, here.keysym);
            }
        }
        key
    }

    pub(super) fn offered(layout: Option<&Layout>) -> Vec<Key> {
        let table = super::super::keys().iter().filter(|k| !k.keysym.is_empty());
        let Some(layout) = layout else {
            return table.cloned().collect();
        };
        let mut list: Vec<Key> = table
            .filter(|k| !k.punctuation() || !layout.places(k).is_empty())
            .cloned()
            .collect();
        for &(_, sym) in layout.0.iter().flatten() {
            if let Some(key) = code_of(sym).and_then(signed) {
                // One with a code of SharpHook's is there already.
                if !list.iter().any(|k| k.keysym == key.keysym) {
                    list.push(key);
                }
            }
        }
        list
    }

    /// Whether the key at an evdev code is this shortcut's. Without a layout to ask, or for a key that prints no
    /// sign, its place on a US keyboard says it.
    pub fn evdev_is(code: i64, evdev: u16) -> bool {
        by_code(code).is_some_and(|key| match current(PRESS) {
            Some(layout) => on(&layout, &key, evdev),
            None => key.evdev == evdev,
        })
    }

    pub(super) fn on(layout: &Layout, key: &Key, evdev: u16) -> bool {
        // F13 to F24 print other signs on Linux, and are still themselves.
        if key.sign().is_none() && !key.punctuation() && key.evdev != 0 {
            return key.evdev == evdev;
        }
        let places = layout.places(key);
        // A letter this alphabet lacks keeps its place.
        places.contains(&evdev) || (places.is_empty() && !key.punctuation() && key.evdev == evdev)
    }

    #[cfg(test)]
    thread_local! {
        /// The tests' keyboard: never the one of the computer they run on.
        pub static FAKE: std::cell::RefCell<Option<Arc<Layout>>> = const { std::cell::RefCell::new(None) };
    }

    #[cfg(test)]
    pub(super) fn current(_: u64) -> Option<Arc<Layout>> {
        FAKE.with_borrow(Clone::clone)
    }

    /// The layout, asked again when what is known is older than `age` seconds. None without a desktop to ask.
    #[cfg(not(test))]
    pub(super) fn current(age: u64) -> Option<Arc<Layout>> {
        use std::sync::Mutex;
        use std::time::Instant;
        type Known = Option<(Instant, Option<Arc<Layout>>)>;
        static KNOWN: Mutex<Known> = Mutex::new(None);
        let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, layout)) = known.as_ref() {
            if at.elapsed().as_secs() < age {
                return layout.clone();
            }
        }
        let last = known.take().and_then(|(_, layout)| layout);
        let layout = ask().map(Arc::new).or(last);
        *known = Some((Instant::now(), layout.clone()));
        layout
    }

    /// On a thread of its own: a desktop that hangs must not hold the program.
    #[cfg(not(test))]
    fn ask() -> Option<Layout> {
        let (tx, rx) = std::sync::mpsc::channel();
        let read = move || {
            let layout = if crate::x11input::session() {
                crate::x11input::layout()
            } else {
                wayland()
            };
            let _ = tx.send(layout);
        };
        std::thread::Builder::new().spawn(read).ok()?;
        rx.recv_timeout(std::time::Duration::from_millis(500)).ok().flatten()
    }

    /// Wayland gives its keyboards' layout to any program. Which one of several is in use it tells only the
    /// window in front, so their order counts.
    pub(super) fn wayland() -> Option<Layout> {
        use wayland_client::protocol::{wl_keyboard, wl_registry, wl_seat};
        use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};

        #[derive(Default)]
        struct Asked(Option<Layout>);
        impl Dispatch<wl_registry::WlRegistry, ()> for Asked {
            fn event(
                _: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
                queue: &QueueHandle<Self>,
            ) {
                if let wl_registry::Event::Global { name, interface, .. } = event {
                    if interface == wl_seat::WlSeat::interface().name {
                        registry.bind::<wl_seat::WlSeat, _, _>(name, 1, queue, ());
                    }
                }
            }
        }
        impl Dispatch<wl_seat::WlSeat, ()> for Asked {
            fn event(
                _: &mut Self,
                seat: &wl_seat::WlSeat,
                event: wl_seat::Event,
                _: &(),
                _: &Connection,
                queue: &QueueHandle<Self>,
            ) {
                if let wl_seat::Event::Capabilities {
                    capabilities: WEnum::Value(has),
                } = event
                {
                    if has.contains(wl_seat::Capability::Keyboard) {
                        seat.get_keyboard(queue, ());
                    }
                }
            }
        }
        impl Dispatch<wl_keyboard::WlKeyboard, ()> for Asked {
            fn event(
                asked: &mut Self,
                _: &wl_keyboard::WlKeyboard,
                event: wl_keyboard::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_keyboard::Event::Keymap {
                    format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                    fd,
                    size,
                } = event
                {
                    let context = xkb::Context::new(xkb::CONTEXT_NO_DEFAULT_INCLUDES);
                    // SAFETY: the compositor's own keymap, mapped privately for the call.
                    let map = unsafe {
                        xkb::Keymap::new_from_fd(
                            &context,
                            fd,
                            size as usize,
                            xkb::KEYMAP_FORMAT_TEXT_V1,
                            xkb::KEYMAP_COMPILE_NO_FLAGS,
                        )
                    };
                    if let Ok(Some(map)) = map {
                        asked.0 = Some(Layout::from_keymap(&map));
                    }
                }
            }
        }

        let connection = Connection::connect_to_env().ok()?;
        let mut queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        let mut asked = Asked::default();
        // The seats, what they have, the keyboard's layout.
        for _ in 0..3 {
            queue.roundtrip(&mut asked).ok()?;
        }
        asked.0
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_search_offers_the_sign_itself_first() {
        let key = |name: &str| super::Key {
            name: name.into(),
            ..super::super::keys()[0].clone()
        };
        // A Brazilian keyboard has "/" at the end of the table, after the media and keypad keys.
        let mut list = ["Play/Pause", "Num /", "F1", "1", "/"].map(key);
        super::order(&mut list);
        assert_eq!(list.map(|k| k.name), ["1", "/", "Play/Pause", "F1", "Num /"]);
    }

    use super::*;

    /// What Windows' "Portuguese (Brazil ABNT2)" says for each virtual key.
    fn abnt2(vk: u16) -> Option<char> {
        Some(match vk {
            0x6e => ',',
            0xba => 'ç',
            0xbb => '=',
            0xbc => ',',
            0xbd => '-',
            0xbe => '.',
            0xbf => ';',
            0xc0 => '\'',
            0xc1 => '/',
            0xc2 => '.',
            0xdb => '´',
            0xdc => ']',
            0xdd => '[',
            0xde => '~',
            0xe2 => '\\',
            _ => return None,
        })
    }

    #[test]
    fn windows_names_follow_a_brazilian_layout_and_the_codes_stay() {
        let list = windows::offered(&abnt2);
        let key = |name: &str| {
            let mut same = list.iter().filter(|k| k.name == name);
            let one = same.next().map(|k| (k.code, k.vk));
            assert!(same.next().is_none(), "{name} twice");
            one
        };
        for (name, code, vk) in [
            ("Ç", 59, 0xba),
            (";", 47, 0xbf),
            ("'", 192, 0xc0),
            ("/", 0x30c1, 0xc1),
            ("´", 91, 0xdb),
            ("]", 93, 0xdc),
            ("[", 92, 0xdd),
            ("~", 222, 0xde),
            ("\\", 153, 0xe2),
            (",", 44, 0xbc),
            ("Num ,", 110, 0x6e),
            ("Num .", 0x30c2, 0xc2),
            ("K", 75, 0x4b),
        ] {
            assert_eq!(key(name), Some((code, vk)), "{name}");
        }
        assert_eq!(key("`"), None);
        assert_eq!(key("Key 8"), None);
        // Saved on Linux by its sign: the same key here.
        let cedilla = windows::local(signed(code_of(0xe7).unwrap()).unwrap(), &abnt2);
        assert_eq!((cedilla.name.as_str(), cedilla.vk), ("Ç", 0xba));
        // One this keyboard lacks is never another.
        assert_eq!(windows::local(signed(code_of(0xdf).unwrap()).unwrap(), &abnt2).vk, 0);
    }

    /// The table above against Windows' own layout. Wine has only the one of its display.
    #[cfg(windows)]
    #[test]
    fn windows_itself_says_the_same_of_a_brazilian_layout() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            LoadKeyboardLayoutW, UnloadKeyboardLayout, KLF_NOTELLSHELL,
        };
        let id: Vec<u16> = "00010416\0".encode_utf16().collect();
        // SAFETY: a NUL-terminated name, and the layout loaded here is let go below.
        let layout = unsafe { LoadKeyboardLayoutW(id.as_ptr(), KLF_NOTELLSHELL) };
        let differ: Vec<_> = windows::OEM
            .chain([0x6e])
            .map(|vk| (vk, windows::sign_on(vk, layout), abnt2(vk)))
            .filter(|(_, has, expected)| has.and_then(|c| c.to_lowercase().next()) != *expected)
            .collect();
        unsafe { UnloadKeyboardLayout(layout) };
        if crate::under_wine() {
            return println!("Wine: differs in {differ:?}");
        }
        assert!(differ.is_empty(), "{differ:?}");
    }

    #[test]
    fn a_sign_and_its_code_make_a_round_trip_beside_sharphook() {
        for sym in [0x3c, 0xe7, 0x6eb, 0x7e1, 0xfe51, 0xfe53, 0xffac] {
            let code = code_of(sym).unwrap();
            assert_eq!(sym_of(code), Some(sym));
            assert!(i16::try_from(code).is_ok());
            assert!(super::super::keys().iter().all(|k| k.code != code));
        }
        assert_eq!(code_of(0x0100_20ac), None);
        assert!([0, 1, 99999].iter().all(|code| by_code(*code).is_none()));
    }

    #[cfg(not(windows))]
    fn layout(names: &str) -> Layout {
        use xkbcommon::xkb;
        let map = xkb::Keymap::new_from_names(
            &xkb::Context::new(xkb::CONTEXT_NO_FLAGS),
            "evdev",
            "abnt2",
            names,
            "",
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        );
        Layout::from_keymap(&map.expect("xkeyboard-config is installed"))
    }

    #[cfg(not(windows))]
    #[test]
    fn a_brazilian_keyboard_offers_and_fires_the_keys_it_shows() {
        let br = layout("br");
        linux::FAKE.set(Some(br.clone().into()));
        let list = offered(0);
        for (name, sym, evdev) in [
            ("Ç", "ccedilla", 39),
            (";", "semicolon", 53),
            ("'", "apostrophe", 41),
            ("/", "slash", 89),
            ("´", "dead_acute", 26),
            ("]", "bracketright", 43),
            ("[", "bracketleft", 27),
            ("~", "dead_tilde", 40),
            ("\\", "backslash", 86),
            ("Num ,", "KP_Separator", 83),
            ("Num 7", "KP_7", 71),
            ("7", "7", 8),
            ("Print Screen", "Print", 99),
        ] {
            let key = list.iter().find(|k| k.name == name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(key.keysym, sym);
            let fires: Vec<u16> = (0..248).filter(|e| evdev_is(key.code, *e)).collect();
            assert_eq!(fires, [evdev], "{name}");
        }
        // Only behind Shift there: it can't be offered, and no other key answers for it.
        assert!(!list.iter().any(|k| k.name == "`"));
        assert!((0..248).all(|e| !evdev_is(192, e)));
        // The code of "/" stays what it was, saved ones are always listed, and F13 is still F13.
        assert_eq!(by_name("/").map(|k| k.code), Some(47));
        assert_eq!(by_name("slash").map(|k| k.code), Some(47));
        assert!(offered(192).iter().any(|k| k.code == 192));
        assert!(evdev_is(-4096, 183));
        // Saved on Windows by its place.
        assert_eq!(by_code(153).map(|k| k.name).as_deref(), Some("\\"));
        assert_eq!(by_code(0x30c1).map(|k| k.keysym).as_deref(), Some("slash"));
        linux::FAKE.set(None);
        // Nothing to ask: a US keyboard's places.
        assert!(evdev_is(47, 53) && !evdev_is(47, 89));
    }

    #[cfg(not(windows))]
    #[test]
    fn other_layouts_keep_their_digits_and_latin_letters() {
        let slash = by_code(47).unwrap();
        // The number row needs Shift in France, and "." too: no key prints it alone.
        let fr = layout("fr");
        assert_eq!(fr.places(&by_code(49).unwrap()), [2]);
        assert_eq!(fr.places(&by_code(65).unwrap()), [16]);
        assert!(fr.places(&by_code(46).unwrap()).is_empty());
        // The first layout answers, and the second for what only it has.
        let two = layout("us,br");
        assert_eq!(two.places(&slash), [53]);
        assert_eq!(two.places(&signed(code_of(0xe7).unwrap()).unwrap()), [39]);
        let intl = layout("us(intl)");
        assert_eq!(intl.places(&by_code(222).unwrap()), [40]);
        assert_eq!(intl.places(&by_code(192).unwrap()), [41]);
        // K stays where it is with no Latin letters at all.
        let ru = layout("ru");
        assert!(linux::on(&ru, &by_code(75).unwrap(), 37));
        assert!(linux::offered(Some(&ru)).iter().any(|k| k.name == "Л"));
    }

    /// By hand, on a Wayland desktop: `cargo test this_desktop -- --ignored --nocapture`.
    #[cfg(not(windows))]
    #[test]
    #[ignore = "needs a Wayland desktop with a keyboard"]
    fn this_desktop_tells_its_layout() {
        let layout = linux::wayland().expect("no layout");
        let names: Vec<String> = linux::offered(Some(&layout)).into_iter().map(|k| k.name).collect();
        println!("{}", names.join("  "));
        assert!(names.len() > 60);
    }
}
