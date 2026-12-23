//! Runtime-loaded bindings for `libgtk-layer-shell.so.0` (GTK3 `zwlr_layer_shell_v1`).
//!
//! Loading via `dlopen` keeps Linux builds portable (no build-time `gtk-layer-shell-dev`
//! requirement) while unlocking full native Wayland overlay surfaces whenever
//! `libgtk-layer-shell.so.0` and a `wlr-layer-shell` compositor (Hyprland, Sway, River,
//! niri, Wayfire, etc.) are present at runtime.

use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::OnceLock;

use gdk::Monitor as GdkMonitor;
use glib::object::ObjectType as _;

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Layer {
    Background = 0,
    Bottom = 1,
    Top = 2,
    Overlay = 3,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left = 0,
    Right = 1,
    Top = 2,
    Bottom = 3,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum KeyboardMode {
    None = 0,
    Exclusive = 1,
    OnDemand = 2,
}

struct LayerShellApi {
    is_supported: unsafe extern "C" fn() -> c_int,
    init_for_window: unsafe extern "C" fn(*mut c_void),
    is_layer_window: unsafe extern "C" fn(*mut c_void) -> c_int,
    set_namespace: unsafe extern "C" fn(*mut c_void, *const c_char),
    set_layer: unsafe extern "C" fn(*mut c_void, c_int),
    set_monitor: unsafe extern "C" fn(*mut c_void, *mut c_void),
    set_anchor: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    set_margin: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    set_exclusive_zone: unsafe extern "C" fn(*mut c_void, c_int),
    set_keyboard_mode: unsafe extern "C" fn(*mut c_void, c_int),
}

// SAFETY: Function pointers loaded from a process-lifetime shared library are immutable and Send+Sync.
unsafe impl Send for LayerShellApi {}
unsafe impl Sync for LayerShellApi {}

static API: OnceLock<Option<LayerShellApi>> = OnceLock::new();

unsafe fn load_sym<T>(handle: *mut c_void, name: &[u8]) -> Option<T> {
    let ptr = libc::dlsym(handle, name.as_ptr() as *const c_char);
    if ptr.is_null() {
        return None;
    }
    Some(std::mem::transmute_copy(&ptr))
}

fn api() -> Option<&'static LayerShellApi> {
    API.get_or_init(|| unsafe {
        let candidates = [
            b"libgtk-layer-shell.so.0\0".as_slice(),
            b"libgtk-layer-shell.so\0".as_slice(),
        ];
        let mut handle = std::ptr::null_mut();
        for soname in candidates {
            handle = libc::dlopen(
                soname.as_ptr() as *const c_char,
                libc::RTLD_NOW | libc::RTLD_LOCAL,
            );
            if !handle.is_null() {
                break;
            }
        }
        if handle.is_null() {
            return None;
        }

        Some(LayerShellApi {
            is_supported: load_sym(handle, b"gtk_layer_is_supported\0")?,
            init_for_window: load_sym(handle, b"gtk_layer_init_for_window\0")?,
            is_layer_window: load_sym(handle, b"gtk_layer_is_layer_window\0")?,
            set_namespace: load_sym(handle, b"gtk_layer_set_namespace\0")?,
            set_layer: load_sym(handle, b"gtk_layer_set_layer\0")?,
            set_monitor: load_sym(handle, b"gtk_layer_set_monitor\0")?,
            set_anchor: load_sym(handle, b"gtk_layer_set_anchor\0")?,
            set_margin: load_sym(handle, b"gtk_layer_set_margin\0")?,
            set_exclusive_zone: load_sym(handle, b"gtk_layer_set_exclusive_zone\0")?,
            set_keyboard_mode: load_sym(handle, b"gtk_layer_set_keyboard_mode\0")?,
        })
    })
    .as_ref()
}

pub fn library_loaded() -> bool {
    api().is_some()
}

/// Returns true iff `libgtk-layer-shell` is loaded AND the active Wayland compositor
/// supports `zwlr_layer_shell_v1`. Must be called on the GTK main thread once GTK is initialized.
pub fn is_supported() -> bool {
    let Some(lib) = api() else {
        return false;
    };
    unsafe { (lib.is_supported)() != 0 }
}

fn gtk_win_ptr(win: &gtk::ApplicationWindow) -> *mut c_void {
    win.as_ptr() as *mut c_void
}

pub fn init_for_window(win: &gtk::ApplicationWindow) -> bool {
    let Some(lib) = api() else {
        return false;
    };
    unsafe {
        let ptr = gtk_win_ptr(win);
        if (lib.is_layer_window)(ptr) == 0 {
            (lib.init_for_window)(ptr);
        }
        (lib.is_layer_window)(ptr) != 0
    }
}

pub fn is_layer_window(win: &gtk::ApplicationWindow) -> bool {
    let Some(lib) = api() else {
        return false;
    };
    unsafe { (lib.is_layer_window)(gtk_win_ptr(win)) != 0 }
}

pub fn set_namespace(win: &gtk::ApplicationWindow, namespace: &str) {
    let Some(lib) = api() else {
        return;
    };
    if let Ok(c_ns) = CString::new(namespace) {
        unsafe {
            (lib.set_namespace)(gtk_win_ptr(win), c_ns.as_ptr());
        }
    }
}

pub fn set_layer(win: &gtk::ApplicationWindow, layer: Layer) {
    let Some(lib) = api() else {
        return;
    };
    unsafe {
        (lib.set_layer)(gtk_win_ptr(win), layer as c_int);
    }
}

pub fn set_monitor(win: &gtk::ApplicationWindow, monitor: Option<&GdkMonitor>) {
    let Some(lib) = api() else {
        return;
    };
    let mon_ptr = match monitor {
        Some(m) => m.as_ptr() as *mut c_void,
        None => std::ptr::null_mut(),
    };
    unsafe {
        (lib.set_monitor)(gtk_win_ptr(win), mon_ptr);
    }
}

pub fn set_anchor(win: &gtk::ApplicationWindow, edge: Edge, anchored: bool) {
    let Some(lib) = api() else {
        return;
    };
    unsafe {
        (lib.set_anchor)(gtk_win_ptr(win), edge as c_int, i32::from(anchored));
    }
}

pub fn set_margin(win: &gtk::ApplicationWindow, edge: Edge, margin_px: i32) {
    let Some(lib) = api() else {
        return;
    };
    unsafe {
        (lib.set_margin)(gtk_win_ptr(win), edge as c_int, margin_px);
    }
}

pub fn set_exclusive_zone(win: &gtk::ApplicationWindow, zone: i32) {
    let Some(lib) = api() else {
        return;
    };
    unsafe {
        (lib.set_exclusive_zone)(gtk_win_ptr(win), zone);
    }
}

pub fn set_keyboard_mode(win: &gtk::ApplicationWindow, mode: KeyboardMode) {
    let Some(lib) = api() else {
        return;
    };
    unsafe {
        (lib.set_keyboard_mode)(gtk_win_ptr(win), mode as c_int);
    }
}
