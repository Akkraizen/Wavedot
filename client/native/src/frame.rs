use slint::Color;

fn colorref(color: Color) -> u32 {
    u32::from_le_bytes([color.red(), color.green(), color.blue(), 0])
}

#[cfg(target_os = "windows")]
mod menu {
    use windows_sys::{
        w,
        Wdk::System::SystemServices::RtlGetVersion,
        Win32::System::{
            LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
            SystemInformation::OSVERSIONINFOW,
        },
    };

    const FIRST_BUILD: u32 = 18362;
    const SET_PREFERRED_APP_MODE: usize = 135;
    const FLUSH_MENU_THEMES: usize = 136;
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;

    fn supported() -> bool {
        let mut version = OSVERSIONINFOW {
            dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
            ..Default::default()
        };
        unsafe { RtlGetVersion(&mut version) == 0 && version.dwBuildNumber >= FIRST_BUILD }
    }

    pub fn paint(dark: bool) {
        if !supported() {
            return;
        }
        unsafe {
            let library = LoadLibraryExW(
                w!("uxtheme.dll"),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if library.is_null() {
                return;
            }
            let prefer = GetProcAddress(library, SET_PREFERRED_APP_MODE as _);
            let flush = GetProcAddress(library, FLUSH_MENU_THEMES as _);
            if let (Some(prefer), Some(flush)) = (prefer, flush) {
                let prefer: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(prefer);
                let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
                prefer(if dark { FORCE_DARK } else { FORCE_LIGHT });
                flush();
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod caption {
    use super::{colorref, menu};
    use crate::ui;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::{ComponentHandle, Global};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
    };

    #[derive(Default)]
    pub struct Frame {
        painted: Option<(isize, [u32; 4])>,
    }

    impl Frame {
        pub fn reset(&mut self) {
            self.painted = None;
        }

        pub fn paint(&mut self, window: &ui::App) {
            let handle = window.window().window_handle();
            let Ok(handle) = handle.window_handle() else {
                return;
            };
            let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                return;
            };
            let hwnd = handle.hwnd.get();
            let theme = ui::Theme::get(window);
            let values = [
                theme.get_dark() as u32,
                colorref(theme.get_panel()),
                colorref(theme.get_text()),
                colorref(theme.get_high()),
            ];
            if self.painted == Some((hwnd, values)) {
                return;
            }
            self.painted = Some((hwnd, values));
            menu::paint(theme.get_dark());
            let attributes = [
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                DWMWA_CAPTION_COLOR,
                DWMWA_TEXT_COLOR,
                DWMWA_BORDER_COLOR,
            ];
            for (attribute, value) in attributes.into_iter().zip(&values) {
                unsafe {
                    DwmSetWindowAttribute(
                        hwnd as _,
                        attribute as u32,
                        std::ptr::from_ref(value).cast(),
                        size_of::<u32>() as u32,
                    );
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub use caption::Frame;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_use_the_windows_byte_order() {
        assert_eq!(colorref(Color::from_rgb_u8(0x21, 0x1f, 0x26)), 0x0026_1f21);
        assert_eq!(colorref(Color::from_rgb_u8(0xff, 0, 0)), 0x0000_00ff);
    }
}
