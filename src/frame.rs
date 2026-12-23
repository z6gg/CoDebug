//! What Windows draws around our window. We have our own title bar, so we ask for the rest.

#[cfg(windows)]
mod win {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Dwm::*;
    use windows_sys::Win32::Graphics::Gdi::{BLACKNESS, CreateRectRgn, GetDC, PatBlt, ReleaseDC, SetWindowRgn};
    use windows_sys::Win32::UI::Controls::MARGINS;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

    fn handle(w: &impl HasWindowHandle) -> Option<HWND> {
        match w.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND),
            _ => None,
        }
    }

    fn dress(w: &impl HasWindowHandle, corners: DWM_WINDOW_CORNER_PREFERENCE, edge: u32, top: i32) {
        let Some(h) = handle(w) else { return };
        let rim = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: top, cyBottomHeight: 0 };
        unsafe {
            DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const corners).cast(), 4);
            DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as u32, (&raw const edge).cast(), 4);
            DwmExtendFrameIntoClientArea(h, &rim);
        }
    }

    /// The round corners and the shadow other windows have.
    pub fn polish(w: &impl HasWindowHandle) {
        dress(w, DWMWCP_ROUND, DWMWA_COLOR_DEFAULT, 1);
    }

    /// Nothing at all, for when the window is not a box any more.
    pub fn bare(w: &impl HasWindowHandle) {
        dress(w, DWMWCP_DONOTROUND, DWMWA_COLOR_NONE, 0);
        // under our picture Windows keeps one of its own, white until someone paints it. All zeros is see-through
        if let Some(h) = handle(w) {
            let mut r = RECT::default();
            unsafe {
                let dc = GetDC(h);
                GetClientRect(h, &mut r);
                PatBlt(dc, 0, 0, r.right, r.bottom, BLACKNESS);
                ReleaseDC(h, dc);
                // and the first row stays part of the frame, so it is cut off
                SetWindowRgn(h, CreateRectRgn(0, 1, r.right, r.bottom), 1);
            }
        }
    }
}

#[cfg(windows)]
pub use win::{bare, polish};

#[cfg(not(windows))]
pub fn polish<T>(_: &T) {}

#[cfg(not(windows))]
pub fn bare<T>(_: &T) {}
