use image::imageops::{self, FilterType};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

const MARGIN: u32 = 16;

#[cfg(target_os = "windows")]
fn size() -> u32 {
    use windows_sys::Win32::UI::{
        HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi},
        WindowsAndMessaging::SM_CXSMICON,
    };
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
    u32::try_from(size).unwrap_or_default().max(16)
}

#[cfg(not(target_os = "windows"))]
fn size() -> u32 {
    64
}

fn draw(size: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let bytes = include_bytes!("../../android/res/drawable-nodpi/icon.png");
    let icon = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = icon.dimensions();
    let logo = imageops::crop_imm(
        &icon,
        MARGIN,
        MARGIN,
        width - 2 * MARGIN,
        height - 2 * MARGIN,
    )
    .to_image();
    let small = imageops::resize(&logo, size, size, FilterType::Lanczos3);
    Some(SharedPixelBuffer::clone_from_slice(
        small.as_raw(),
        size,
        size,
    ))
}

pub fn tray() -> Option<Image> {
    draw(size()).map(Image::from_rgba8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_is_drawn_at_the_requested_size() {
        for size in [16, 20, 24, 32] {
            let buffer = draw(size).unwrap();
            assert_eq!((buffer.width(), buffer.height()), (size, size));
            let bright = buffer.as_slice().iter().any(|p| p.r > 220 && p.a == 255);
            assert!(bright, "{size}");
        }
    }
}
