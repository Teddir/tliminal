//! Native macOS input synthesis, Dock enumeration, media/volume control,
//! display wake/sleep, Accessibility checks, and LAN interface inspection.

use crate::protocol::{
    app_monogram_and_accent, ButtonAction, DockApp, MediaCmd, Modifier, MouseBtn, NetworkInfo,
    NowPlaying, SpaceCmd, SystemCmd,
};
use std::collections::HashSet;
use std::ffi::{c_char, c_void};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

// CoreGraphics constants
const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
const K_CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
const K_CG_EVENT_MOUSE_MOVED: u32 = 5;
const K_CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6;
const K_CG_EVENT_RIGHT_MOUSE_DRAGGED: u32 = 7;
const K_CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
const K_CG_EVENT_OTHER_MOUSE_UP: u32 = 26;
const K_CG_EVENT_OTHER_MOUSE_DRAGGED: u32 = 27;

const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;
const K_CG_MOUSE_BUTTON_RIGHT: u32 = 1;
const K_CG_MOUSE_BUTTON_CENTER: u32 = 2;

const K_CG_MOUSE_EVENT_CLICK_STATE: u32 = 1;
const K_CG_SCROLL_EVENT_UNIT_PIXEL: u32 = 0;
const K_CG_HID_EVENT_TAP: u32 = 0;

// CGEventFlags
const K_CG_EVENT_FLAG_MASK_SHIFT: u64 = 0x0002_0000;
const K_CG_EVENT_FLAG_MASK_CONTROL: u64 = 0x0004_0000;
const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 0x0008_0000;
const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x0010_0000;

// NX_KEYTYPE values for hardware media & brightness keys
const NX_KEYTYPE_SOUND_UP: i32 = 0;
const NX_KEYTYPE_SOUND_DOWN: i32 = 1;
const NX_KEYTYPE_BRIGHTNESS_UP: i32 = 2;
const NX_KEYTYPE_BRIGHTNESS_DOWN: i32 = 3;
const NX_KEYTYPE_MUTE: i32 = 7;
const NX_KEYTYPE_PLAY: i32 = 16;
const NX_KEYTYPE_NEXT: i32 = 17;
const NX_KEYTYPE_PREVIOUS: i32 = 18;

const NS_EVENT_TYPE_SYSTEM_DEFINED: usize = 14;
const NS_EVENT_SUBTYPE_MEDIA: i16 = 8;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    static kAXTrustedCheckOptionPrompt: *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        num_values: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *const c_void;
    fn CFRelease(cf: *const c_void);
    static kCFBooleanTrue: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *const c_void) -> CGPoint;
    fn CGEventCreateMouseEvent(
        source: *const c_void,
        mouse_type: u32,
        mouse_cursor_position: CGPoint,
        mouse_button: u32,
    ) -> *mut c_void;
    fn CGEventCreateScrollWheelEvent2(
        source: *const c_void,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        wheel2: i32,
        wheel3: i32,
    ) -> *mut c_void;
    fn CGEventCreateKeyboardEvent(
        source: *const c_void,
        virtual_key: u16,
        key_down: bool,
    ) -> *mut c_void;
    fn CGEventKeyboardSetUnicodeString(
        event: *mut c_void,
        string_length: usize,
        unicode_string: *const u16,
    );
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: *mut c_void);
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut u32,
        display_count: *mut u32,
    ) -> i32;
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "objc", kind = "dylib")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

static LEFT_DOWN: AtomicBool = AtomicBool::new(false);
static RIGHT_DOWN: AtomicBool = AtomicBool::new(false);
static MIDDLE_DOWN: AtomicBool = AtomicBool::new(false);
static SCROLL_ACCUM: Mutex<(f32, f32)> = Mutex::new((0.0, 0.0));
static POINTER_ACCUM: Mutex<(f64, f64)> = Mutex::new((0.0, 0.0));

pub fn check_accessibility(prompt: bool) -> bool {
    unsafe {
        if !prompt {
            return AXIsProcessTrusted();
        }
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let dict = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &raw const kCFTypeDictionaryKeyCallBacks as *const c_void,
            &raw const kCFTypeDictionaryValueCallBacks as *const c_void,
        );
        if dict.is_null() {
            return AXIsProcessTrusted();
        }
        let trusted = AXIsProcessTrustedWithOptions(dict);
        CFRelease(dict);
        trusted
    }
}

pub fn open_accessibility_settings() -> Result<(), String> {
    Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn()
        .map_err(|e| format!("Failed to open System Settings: {e}"))?;
    Ok(())
}

fn current_cursor_pos() -> CGPoint {
    unsafe {
        let ev = CGEventCreate(std::ptr::null());
        if ev.is_null() {
            return CGPoint { x: 0.0, y: 0.0 };
        }
        let pos = CGEventGetLocation(ev);
        CFRelease(ev);
        pos
    }
}

fn desktop_bounds() -> (f64, f64, f64, f64) {
    unsafe {
        let mut ids = [0u32; 16];
        let mut count = 0u32;
        let err = CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut count);
        if err == 0 && count > 0 {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for &id in &ids[..count as usize] {
                let r = CGDisplayBounds(id);
                min_x = min_x.min(r.origin.x);
                min_y = min_y.min(r.origin.y);
                max_x = max_x.max(r.origin.x + r.size.width);
                max_y = max_y.max(r.origin.y + r.size.height);
            }
            if min_x.is_finite() && max_x.is_finite() {
                return (min_x, min_y, (max_x - 1.0).max(min_x), (max_y - 1.0).max(min_y));
            }
        }
        let r = CGDisplayBounds(CGMainDisplayID());
        (
            r.origin.x,
            r.origin.y,
            (r.origin.x + r.size.width - 1.0).max(r.origin.x),
            (r.origin.y + r.size.height - 1.0).max(r.origin.y),
        )
    }
}

pub fn move_pointer(dx: f32, dy: f32) {
    if !dx.is_finite() || !dy.is_finite() {
        return;
    }
    let (adj_dx, adj_dy) = {
        let mut accum = POINTER_ACCUM.lock().unwrap_or_else(|e| e.into_inner());
        let nx = accum.0 + dx as f64;
        let ny = accum.1 + dy as f64;
        let ix = nx.trunc();
        let iy = ny.trunc();
        accum.0 = nx - ix;
        accum.1 = ny - iy;
        // Retain sub-pixel movement via float positioning too
        let _ = (ix, iy);
        (dx as f64, dy as f64)
    };
    let pos = current_cursor_pos();
    let (min_x, min_y, max_x, max_y) = desktop_bounds();
    let target = CGPoint {
        x: (pos.x + adj_dx).clamp(min_x, max_x),
        y: (pos.y + adj_dy).clamp(min_y, max_y),
    };

    let (ev_type, btn) = if LEFT_DOWN.load(Ordering::Relaxed) {
        (K_CG_EVENT_LEFT_MOUSE_DRAGGED, K_CG_MOUSE_BUTTON_LEFT)
    } else if RIGHT_DOWN.load(Ordering::Relaxed) {
        (K_CG_EVENT_RIGHT_MOUSE_DRAGGED, K_CG_MOUSE_BUTTON_RIGHT)
    } else if MIDDLE_DOWN.load(Ordering::Relaxed) {
        (K_CG_EVENT_OTHER_MOUSE_DRAGGED, K_CG_MOUSE_BUTTON_CENTER)
    } else {
        (K_CG_EVENT_MOUSE_MOVED, K_CG_MOUSE_BUTTON_LEFT)
    };

    unsafe {
        let ev = CGEventCreateMouseEvent(std::ptr::null(), ev_type, target, btn);
        if !ev.is_null() {
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
    }
}

pub fn mouse_button(button: MouseBtn, action: ButtonAction) {
    let pos = current_cursor_pos();
    let (down_type, up_type, cg_btn, flag) = match button {
        MouseBtn::Left => (
            K_CG_EVENT_LEFT_MOUSE_DOWN,
            K_CG_EVENT_LEFT_MOUSE_UP,
            K_CG_MOUSE_BUTTON_LEFT,
            &LEFT_DOWN,
        ),
        MouseBtn::Right => (
            K_CG_EVENT_RIGHT_MOUSE_DOWN,
            K_CG_EVENT_RIGHT_MOUSE_UP,
            K_CG_MOUSE_BUTTON_RIGHT,
            &RIGHT_DOWN,
        ),
        MouseBtn::Middle => (
            K_CG_EVENT_OTHER_MOUSE_DOWN,
            K_CG_EVENT_OTHER_MOUSE_UP,
            K_CG_MOUSE_BUTTON_CENTER,
            &MIDDLE_DOWN,
        ),
    };

    let post_btn = |ev_type: u32, click_state: i64| unsafe {
        let ev = CGEventCreateMouseEvent(std::ptr::null(), ev_type, pos, cg_btn);
        if !ev.is_null() {
            CGEventSetIntegerValueField(ev, K_CG_MOUSE_EVENT_CLICK_STATE, click_state);
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
    };

    match action {
        ButtonAction::Down => {
            flag.store(true, Ordering::Relaxed);
            post_btn(down_type, 1);
        }
        ButtonAction::Up => {
            flag.store(false, Ordering::Relaxed);
            post_btn(up_type, 1);
        }
        ButtonAction::Click => {
            flag.store(false, Ordering::Relaxed);
            post_btn(down_type, 1);
            post_btn(up_type, 1);
        }
        ButtonAction::DoubleClick => {
            flag.store(false, Ordering::Relaxed);
            post_btn(down_type, 1);
            post_btn(up_type, 1);
            post_btn(down_type, 2);
            post_btn(up_type, 2);
        }
    }
}

pub fn scroll(dx: f32, dy: f32, _smooth: bool) {
    if !dx.is_finite() || !dy.is_finite() {
        return;
    }
    let (ix, iy) = {
        let mut accum = SCROLL_ACCUM.lock().unwrap_or_else(|e| e.into_inner());
        let nx = accum.0 + dx;
        let ny = accum.1 + dy;
        let tx = nx.trunc() as i32;
        let ty = ny.trunc() as i32;
        accum.0 = nx - tx as f32;
        accum.1 = ny - ty as f32;
        (tx, ty)
    };
    if ix == 0 && iy == 0 {
        return;
    }
    unsafe {
        let ev = CGEventCreateScrollWheelEvent2(
            std::ptr::null(),
            K_CG_SCROLL_EVENT_UNIT_PIXEL,
            2,
            iy,
            ix,
            0,
        );
        if !ev.is_null() {
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
    }
}

fn modifiers_to_flags(modifiers: &[Modifier]) -> u64 {
    let mut flags = 0u64;
    for m in modifiers {
        match m {
            Modifier::Cmd => flags |= K_CG_EVENT_FLAG_MASK_COMMAND,
            Modifier::Ctrl => flags |= K_CG_EVENT_FLAG_MASK_CONTROL,
            Modifier::Alt => flags |= K_CG_EVENT_FLAG_MASK_ALTERNATE,
            Modifier::Shift => flags |= K_CG_EVENT_FLAG_MASK_SHIFT,
        }
    }
    flags
}

fn key_to_keycode(key: &str) -> Option<u16> {
    let lower = key.to_lowercase();
    let code = match lower.as_str() {
        "a" => 0,
        "s" => 1,
        "d" => 2,
        "f" => 3,
        "h" => 4,
        "g" => 5,
        "z" => 6,
        "x" => 7,
        "c" => 8,
        "v" => 9,
        "b" => 11,
        "q" => 12,
        "w" => 13,
        "e" => 14,
        "r" => 15,
        "y" => 16,
        "t" => 17,
        "1" => 18,
        "2" => 19,
        "3" => 20,
        "4" => 21,
        "6" => 22,
        "5" => 23,
        "=" | "equal" | "plus" => 24,
        "9" => 25,
        "7" => 26,
        "-" | "minus" => 27,
        "8" => 28,
        "0" => 29,
        "]" | "bracketright" => 30,
        "o" => 31,
        "u" => 32,
        "[" | "bracketleft" => 33,
        "i" => 34,
        "p" => 35,
        "return" | "enter" => 36,
        "l" => 37,
        "j" => 38,
        "'" | "quote" => 39,
        "k" => 40,
        ";" | "semicolon" => 41,
        "\\" | "backslash" => 42,
        "," | "comma" => 43,
        "/" | "slash" => 44,
        "n" => 45,
        "m" => 46,
        "." | "period" => 47,
        "tab" => 48,
        " " | "space" => 49,
        "`" | "backquote" => 50,
        "backspace" | "delete" => 51,
        "escape" | "esc" => 53,
        "forward_delete" | "forwarddelete" | "del" => 117,
        "f1" => 122,
        "f2" => 120,
        "f3" => 99,
        "f4" => 118,
        "f5" => 96,
        "f6" => 97,
        "f7" => 98,
        "f8" => 100,
        "f9" => 101,
        "f10" => 109,
        "f11" => 103,
        "f12" => 111,
        "home" => 115,
        "end" => 119,
        "pageup" | "page_up" => 116,
        "pagedown" | "page_down" => 121,
        "arrowleft" | "left" => 123,
        "arrowright" | "right" => 124,
        "arrowdown" | "down" => 125,
        "arrowup" | "up" => 126,
        _ => return None,
    };
    Some(code)
}

fn post_keycode(keycode: u16, flags: u64, down: bool) {
    unsafe {
        let ev = CGEventCreateKeyboardEvent(std::ptr::null(), keycode, down);
        if !ev.is_null() {
            CGEventSetFlags(ev, flags);
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
    }
}

pub fn send_key_event(key: &str, modifiers: &[Modifier], down: bool) {
    if let Some(code) = key_to_keycode(key) {
        let flags = modifiers_to_flags(modifiers);
        post_keycode(code, flags, down);
    }
}

pub fn send_key_combo(key: &str, modifiers: &[Modifier]) {
    if let Some(code) = key_to_keycode(key) {
        let flags = modifiers_to_flags(modifiers);
        post_keycode(code, flags, true);
        post_keycode(code, flags, false);
    } else if key.chars().count() == 1 && modifiers.is_empty() {
        type_unicode(key);
    }
}

pub fn type_unicode(text: &str) {
    let mut chunk: Vec<u16> = Vec::with_capacity(20);
    let flush = |buf: &mut Vec<u16>| {
        if buf.is_empty() {
            return;
        }
        unsafe {
            let down = CGEventCreateKeyboardEvent(std::ptr::null(), 0, true);
            if !down.is_null() {
                CGEventKeyboardSetUnicodeString(down, buf.len(), buf.as_ptr());
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                CFRelease(down);
            }
            let up = CGEventCreateKeyboardEvent(std::ptr::null(), 0, false);
            if !up.is_null() {
                CGEventKeyboardSetUnicodeString(up, buf.len(), buf.as_ptr());
                CGEventPost(K_CG_HID_EVENT_TAP, up);
                CFRelease(up);
            }
        }
        buf.clear();
    };

    for ch in text.chars() {
        match ch {
            '\n' | '\r' => {
                flush(&mut chunk);
                post_keycode(36, 0, true);
                post_keycode(36, 0, false);
            }
            '\t' => {
                flush(&mut chunk);
                post_keycode(48, 0, true);
                post_keycode(48, 0, false);
            }
            '\x08' => {
                flush(&mut chunk);
                post_keycode(51, 0, true);
                post_keycode(51, 0, false);
            }
            _ => {
                let mut utf16 = [0u16; 2];
                let encoded = ch.encode_utf16(&mut utf16);
                if chunk.len() + encoded.len() > 16 {
                    flush(&mut chunk);
                }
                chunk.extend_from_slice(encoded);
            }
        }
    }
    flush(&mut chunk);
}

fn post_media_key(key: i32) {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let cls = objc_getClass(c"NSEvent".as_ptr());
        if !cls.is_null() {
            let sel_other = sel_registerName(
                c"otherEventWithType:location:modifierFlags:timestamp:windowNumber:context:subtype:data1:data2:"
                    .as_ptr(),
            );
            let sel_cg = sel_registerName(c"CGEvent".as_ptr());

            type OtherEventFn = unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                usize,
                CGPoint,
                usize,
                f64,
                isize,
                *mut c_void,
                i16,
                isize,
                isize,
            ) -> *mut c_void;
            type CgEventFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;

            let send_other: OtherEventFn = std::mem::transmute(objc_msgSend as *const ());
            let send_cg: CgEventFn = std::mem::transmute(objc_msgSend as *const ());

            for &(mod_flags, key_state) in &[(0x0a00usize, 0x0a00isize), (0x0b00usize, 0x0b00isize)] {
                let data1: isize = ((key as isize) << 16) | key_state;
                let ns_ev = send_other(
                    cls,
                    sel_other,
                    NS_EVENT_TYPE_SYSTEM_DEFINED,
                    CGPoint { x: 0.0, y: 0.0 },
                    mod_flags,
                    0.0,
                    0,
                    std::ptr::null_mut(),
                    NS_EVENT_SUBTYPE_MEDIA,
                    data1,
                    -1,
                );
                if !ns_ev.is_null() {
                    let cg_ev = send_cg(ns_ev, sel_cg);
                    if !cg_ev.is_null() {
                        CGEventPost(K_CG_HID_EVENT_TAP, cg_ev);
                    }
                }
            }
        }
        objc_autoreleasePoolPop(pool);
    }
}

pub fn space_action(action: SpaceCmd) {
    match action {
        SpaceCmd::Prev => send_key_combo("left", &[Modifier::Ctrl]),
        SpaceCmd::Next => send_key_combo("right", &[Modifier::Ctrl]),
        SpaceCmd::MissionControl => send_key_combo("up", &[Modifier::Ctrl]),
        SpaceCmd::AppExpose => send_key_combo("down", &[Modifier::Ctrl]),
        SpaceCmd::Desktop => send_key_combo("f11", &[]),
        SpaceCmd::Launchpad => {
            let _ = Command::new("open").arg("-a").arg("Launchpad").spawn();
        }
        SpaceCmd::Spotlight => send_key_combo("space", &[Modifier::Cmd]),
    }
}

fn run_osascript(script: &str) -> bool {
    Command::new("osascript")
        .args(["-e", script])
        .status()
        .is_ok_and(|s| s.success())
}

pub fn media_action(action: MediaCmd) {
    match action {
        MediaCmd::Mute => {
            // Works reliably with OR without macOS Accessibility permission
            if !run_osascript("set volume output muted (not output muted of (get volume settings))")
            {
                post_media_key(NX_KEYTYPE_MUTE);
            }
        }
        MediaCmd::VolumeUp => {
            if !run_osascript(
                "set v to output volume of (get volume settings)\nset volume output volume (v + 6) output muted false",
            ) {
                post_media_key(NX_KEYTYPE_SOUND_UP);
            }
        }
        MediaCmd::VolumeDown => {
            if !run_osascript(
                "set v to output volume of (get volume settings)\nif v < 6 then set v to 6\nset volume output volume (v - 6)",
            ) {
                post_media_key(NX_KEYTYPE_SOUND_DOWN);
            }
        }
        MediaCmd::PlayPause => {
            let mut handled = false;
            if is_process_running("Spotify") {
                handled = run_osascript(r#"tell application "Spotify" to playpause"#);
            } else if is_process_running("Music") {
                handled = run_osascript(r#"tell application "Music" to playpause"#);
            }
            if !handled {
                post_media_key(NX_KEYTYPE_PLAY);
            }
        }
        MediaCmd::Next => {
            let mut handled = false;
            if is_process_running("Spotify") {
                handled = run_osascript(r#"tell application "Spotify" to next track"#);
            } else if is_process_running("Music") {
                handled = run_osascript(r#"tell application "Music" to next track"#);
            }
            if !handled {
                post_media_key(NX_KEYTYPE_NEXT);
            }
        }
        MediaCmd::Prev => {
            let mut handled = false;
            if is_process_running("Spotify") {
                handled = run_osascript(r#"tell application "Spotify" to previous track"#);
            } else if is_process_running("Music") {
                handled = run_osascript(r#"tell application "Music" to previous track"#);
            }
            if !handled {
                post_media_key(NX_KEYTYPE_PREVIOUS);
            }
        }
    }
}

pub fn system_action(action: SystemCmd) -> Result<(), String> {
    match action {
        SystemCmd::WakeDisplay => {
            Command::new("caffeinate")
                .args(["-u", "-t", "2"])
                .spawn()
                .map_err(|e| format!("Wake display failed: {e}"))?;
            // Tiny relative 0px nudge also wakes certain external monitors
            move_pointer(0.0, 0.0);
            Ok(())
        }
        SystemCmd::SleepDisplay => {
            Command::new("pmset")
                .arg("displaysleepnow")
                .spawn()
                .map_err(|e| format!("Sleep display failed: {e}"))?;
            Ok(())
        }
        SystemCmd::LockScreen => {
            send_key_combo("q", &[Modifier::Ctrl, Modifier::Cmd]);
            Ok(())
        }
        SystemCmd::BrightnessUp => {
            post_media_key(NX_KEYTYPE_BRIGHTNESS_UP);
            Ok(())
        }
        SystemCmd::BrightnessDown => {
            post_media_key(NX_KEYTYPE_BRIGHTNESS_DOWN);
            Ok(())
        }
    }
}

fn run_stdout(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn running_app_names_and_bundles() -> HashSet<String> {
    let mut running = HashSet::new();
    if let Some(raw) = run_stdout("lsappinfo", &["list"]) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("bundleID=\"") {
                if let Some(bid) = rest.split('"').next() {
                    if !bid.is_empty() {
                        running.insert(bid.to_lowercase());
                    }
                }
            }
            if let Some((_, rest)) = trimmed.split_once(") \"") {
                if let Some(name) = rest.split('"').next() {
                    if !name.is_empty() {
                        running.insert(name.to_lowercase());
                    }
                }
            }
        }
    }
    running
}

pub fn list_dock_apps() -> Vec<DockApp> {
    let running = running_app_names_and_bundles();
    let mut apps = Vec::new();
    let mut seen = HashSet::new();

    // Finder is always the first Dock icon on macOS
    let (f_mono, f_accent) = app_monogram_and_accent("Finder");
    apps.push(DockApp {
        name: "Finder".to_string(),
        bundle_id: Some("com.apple.finder".to_string()),
        path: Some("/System/Library/CoreServices/Finder.app".to_string()),
        running: true,
        monogram: f_mono,
        accent: f_accent,
    });
    seen.insert("com.apple.finder".to_string());

    if let Some(home) = std::env::var_os("HOME") {
        let plist_path = format!(
            "{}/Library/Preferences/com.apple.dock.plist",
            home.to_string_lossy()
        );
        if let Some(json_str) = run_stdout("plutil", &["-convert", "json", "-o", "-", &plist_path]) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&json_str) {
                if let Some(items) = val.get("persistent-apps").and_then(|v| v.as_array()) {
                    for item in items {
                        let Some(tile) = item.get("tile-data") else {
                            continue;
                        };
                        let name = tile
                            .get("file-label")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        if name.is_empty() {
                            continue;
                        }
                        let bundle_id = tile
                            .get("bundle-identifier")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let key = bundle_id
                            .as_deref()
                            .unwrap_or(&name)
                            .to_lowercase();
                        if !seen.insert(key) {
                            continue;
                        }
                        let path = tile
                            .get("file-data")
                            .and_then(|fd| fd.get("_CFURLString"))
                            .and_then(|v| v.as_str())
                            .map(|s| {
                                s.strip_prefix("file://")
                                    .unwrap_or(s)
                                    .trim_end_matches('/')
                                    .replace("%20", " ")
                            });
                        let is_running = bundle_id
                            .as_ref()
                            .is_some_and(|b| running.contains(&b.to_lowercase()))
                            || running.contains(&name.to_lowercase());
                        let (monogram, accent) = app_monogram_and_accent(&name);
                        apps.push(DockApp {
                            name,
                            bundle_id,
                            path,
                            running: is_running,
                            monogram,
                            accent,
                        });
                    }
                }
            }
        }
    }

    // Fallback default list if Dock plist could not be read
    if apps.len() == 1 {
        for (name, bid) in [
            ("Safari", "com.apple.Safari"),
            ("Mail", "com.apple.mail"),
            ("Messages", "com.apple.MobileSMS"),
            ("Notes", "com.apple.Notes"),
            ("Music", "com.apple.Music"),
            ("Terminal", "com.apple.Terminal"),
            ("System Settings", "com.apple.systempreferences"),
        ] {
            let (monogram, accent) = app_monogram_and_accent(name);
            apps.push(DockApp {
                name: name.to_string(),
                bundle_id: Some(bid.to_string()),
                path: None,
                running: running.contains(&bid.to_lowercase())
                    || running.contains(&name.to_lowercase()),
                monogram,
                accent,
            });
        }
    }

    apps
}

pub fn activate_app(
    bundle_id: Option<&str>,
    name: &str,
    path: Option<&str>,
) -> Result<(), String> {
    if let Some(bid) = bundle_id.filter(|s| !s.is_empty()) {
        if let Ok(status) = Command::new("open").args(["-b", bid]).status() {
            if status.success() {
                return Ok(());
            }
        }
    }
    if let Some(p) = path.filter(|s| !s.is_empty()) {
        if let Ok(status) = Command::new("open").arg(p).status() {
            if status.success() {
                return Ok(());
            }
        }
    }
    let status = Command::new("open")
        .args(["-a", name])
        .status()
        .map_err(|e| format!("Failed to launch {name}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Could not activate {name}"))
    }
}

fn is_process_running(name: &str) -> bool {
    Command::new("pgrep")
        .args(["-xq", name])
        .status()
        .is_ok_and(|s| s.success())
}

pub fn get_now_playing() -> NowPlaying {
    let mut np = NowPlaying::default();

    // Volume & mute from macOS audio output settings
    if let Some(vol_out) = run_stdout("osascript", &["-e", "get volume settings"]) {
        for part in vol_out.split(',') {
            let p = part.trim();
            if let Some(v) = p.strip_prefix("output volume:") {
                if let Ok(n) = v.trim().parse::<u8>() {
                    np.volume = n.min(100);
                }
            } else if let Some(m) = p.strip_prefix("output muted:") {
                np.muted = m.trim().eq_ignore_ascii_case("true");
            }
        }
    }

    // Only query Music/Spotify if already running so we never launch them
    let script_targets = [
        (
            "Spotify",
            r#"tell application "Spotify"
                set st to (player state as string)
                if st is "stopped" then return "stopped"
                set t to name of current track
                set ar to artist of current track
                set al to album of current track
                set dur to (duration of current track) / 1000.0
                set pos to player position
                return st & "|||" & t & "|||" & ar & "|||" & al & "|||" & dur & "|||" & pos
            end tell"#,
        ),
        (
            "Music",
            r#"tell application "Music"
                set st to (player state as string)
                if st is "stopped" then return "stopped"
                set t to name of current track
                set ar to artist of current track
                set al to album of current track
                set dur to duration of current track
                set pos to player position
                return st & "|||" & t & "|||" & ar & "|||" & al & "|||" & dur & "|||" & pos
            end tell"#,
        ),
    ];

    for (app_name, script) in script_targets {
        if !is_process_running(app_name) {
            continue;
        }
        if let Some(raw) = run_stdout("osascript", &["-e", script]) {
            if raw == "stopped" || raw.is_empty() {
                continue;
            }
            let parts: Vec<&str> = raw.split("|||").collect();
            if parts.len() >= 4 {
                let playing = parts[0].trim().eq_ignore_ascii_case("playing");
                let title = parts[1].trim().to_string();
                let artist = parts[2].trim().to_string();
                let album = parts[3].trim().to_string();
                let duration_sec = parts.get(4).and_then(|s| s.trim().parse::<f64>().ok());
                let position_sec = parts.get(5).and_then(|s| s.trim().parse::<f64>().ok());
                let should_take = playing || np.title.is_none();
                if should_take && !title.is_empty() {
                    np.playing = playing;
                    np.title = Some(title);
                    np.artist = (!artist.is_empty()).then_some(artist);
                    np.album = (!album.is_empty()).then_some(album);
                    np.source_app = Some(app_name.to_string());
                    np.duration_sec = duration_sec;
                    np.position_sec = position_sec;
                    if playing {
                        break;
                    }
                }
            }
        }
    }

    np
}

pub fn set_volume(level: u8, muted: Option<bool>) -> Result<(), String> {
    let clamped = level.min(100);
    let script = match muted {
        Some(m) => format!(
            "set volume output volume {clamped} output muted {}",
            if m { "true" } else { "false" }
        ),
        None => format!("set volume output volume {clamped}"),
    };
    let status = Command::new("osascript")
        .args(["-e", &script])
        .status()
        .map_err(|e| format!("Failed to set volume: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("osascript set volume failed".to_string())
    }
}

fn parse_hex_netmask(hex: &str) -> Option<(String, [u8; 4])> {
    let clean = hex.trim().strip_prefix("0x")?;
    let val = u32::from_str_radix(clean, 16).ok()?;
    let bytes = val.to_be_bytes();
    Some((
        format!("{}.{}.{}.{}", bytes[0], bytes[1], bytes[2], bytes[3]),
        bytes,
    ))
}

fn compute_broadcast(ip: &str, mask: [u8; 4]) -> Option<String> {
    let octets: Vec<u8> = ip.split('.').filter_map(|p| p.parse::<u8>().ok()).collect();
    if octets.len() != 4 {
        return None;
    }
    Some(format!(
        "{}.{}.{}.{}",
        (octets[0] & mask[0]) | (!mask[0]),
        (octets[1] & mask[1]) | (!mask[1]),
        (octets[2] & mask[2]) | (!mask[2]),
        (octets[3] & mask[3]) | (!mask[3]),
    ))
}

pub fn network_info() -> NetworkInfo {
    let host_name = run_stdout("scutil", &["--get", "ComputerName"])
        .or_else(|| run_stdout("hostname", &["-s"]))
        .unwrap_or_else(|| "Mac".to_string());
    let os_version = run_stdout("sw_vers", &["-productVersion"])
        .map(|v| format!("macOS {v}"))
        .unwrap_or_else(|| "macOS".to_string());

    let mut default_iface = None;
    if let Some(route_out) = run_stdout("route", &["-n", "get", "default"]) {
        for line in route_out.lines() {
            if let Some(val) = line.trim().strip_prefix("interface:") {
                default_iface = Some(val.trim().to_string());
                break;
            }
        }
    }

    let mut candidates = Vec::new();
    if let Some(ref iface) = default_iface {
        candidates.push(iface.clone());
    }
    for fallback in ["en0", "en1", "en2", "en3", "bridge0"] {
        if !candidates.iter().any(|c| c == fallback) {
            candidates.push(fallback.to_string());
        }
    }

    let mut best_ip = None;
    let mut best_netmask = None;
    let mut best_bcast = None;
    let mut best_mac = None;
    let mut best_iface = None;

    for iface in candidates {
        let Some(out) = run_stdout("ifconfig", &[&iface]) else {
            continue;
        };
        let mut ip = None;
        let mut netmask = None;
        let mut mask_bytes = [255, 255, 255, 0];
        let mut bcast = None;
        let mut mac = None;
        for line in out.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("ether ") {
                mac = rest.split_whitespace().next().map(|s| s.to_lowercase());
            } else if trimmed.starts_with("inet ") {
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if let Some(addr) = parts.get(1) {
                    if !addr.starts_with("127.") && !addr.starts_with("169.254.") {
                        ip = Some((*addr).to_string());
                        if let Some(pos) = parts.iter().position(|p| *p == "netmask") {
                            if let Some(hex) = parts.get(pos + 1) {
                                if let Some((s, b)) = parse_hex_netmask(hex) {
                                    netmask = Some(s);
                                    mask_bytes = b;
                                }
                            }
                        }
                        if let Some(pos) = parts.iter().position(|p| *p == "broadcast") {
                            if let Some(bc) = parts.get(pos + 1) {
                                bcast = Some((*bc).to_string());
                            }
                        }
                    }
                }
            }
        }
        if let Some(found_ip) = ip {
            best_bcast = bcast.or_else(|| compute_broadcast(&found_ip, mask_bytes));
            best_ip = Some(found_ip);
            best_netmask = netmask;
            best_mac = mac;
            best_iface = Some(iface);
            break;
        }
    }

    let ip = best_ip.unwrap_or_else(|| {
        std::net::UdpSocket::bind("0.0.0.0:0")
            .and_then(|s| {
                s.connect("192.0.2.1:80")?;
                s.local_addr()
            })
            .map(|a| a.ip().to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string())
    });

    NetworkInfo {
        host_name,
        os_version,
        ip,
        netmask: best_netmask,
        broadcast_ip: best_bcast,
        mac_address: best_mac,
        interface: best_iface,
    }
}
