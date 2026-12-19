//! The blurred, see-through window background of Windows 11, for a window that draws its own title bar.
use eframe::CreationContext;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE};
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcW, WM_NCACTIVATE};

#[derive(Clone, Copy)]
pub struct Glass(HWND);

/// Windows drops the blur of a window that is not in front. A pinned chart should keep it, so the
/// frame is always told that it is active. The app itself still learns the truth.
unsafe extern "system" fn stay_active(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    let r = DefSubclassProc(h, msg, w, l);
    if msg == WM_NCACTIVATE && w == 0 {
        return DefWindowProcW(h, msg, 1, -1);
    }
    r
}

impl Glass {
    pub fn new(cc: &CreationContext) -> Option<Self> {
        let RawWindowHandle::Win32(w) = cc.window_handle().ok()?.as_raw() else { return None };
        let h = w.hwnd.get() as HWND;
        // SAFETY: the window belongs to this thread and lives as long as the app.
        unsafe { SetWindowSubclass(h, Some(stay_active), 1, 0) };
        Some(Self(h))
    }

    fn set(self, what: i32, value: u32) -> bool {
        // SAFETY: every attribute used here takes a 4-byte value.
        unsafe { DwmSetWindowAttribute(self.0, what as u32, (&raw const value).cast(), 4) == 0 }
    }

    /// Returns false where Windows cannot do it (before Windows 11 22H2).
    pub fn apply(self, on: bool, dark: bool, border: [u8; 3]) -> bool {
        // No frame inside the window: Windows would paint its own title bar buttons there.
        let m = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 0 };
        // SAFETY: plain call with a valid window and a local struct.
        unsafe { DwmExtendFrameIntoClientArea(self.0, &m) };
        self.set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32);
        self.set(DWMWA_WINDOW_CORNER_PREFERENCE, 2); // round
        self.set(DWMWA_BORDER_COLOR, u32::from_le_bytes([border[0], border[1], border[2], 0]));
        self.set(DWMWA_CAPTION_COLOR, 0xFFFF_FFFE); // none
        self.set(DWMWA_SYSTEMBACKDROP_TYPE, if on { 3 } else { 1 }) && on // acrylic or none
    }
}
