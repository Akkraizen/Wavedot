#![no_std]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

#[no_mangle]
pub extern "C" fn buffer() -> u32 {
    0
}

#[no_mangle]
pub extern "C" fn wavedot(operation: u32, _: u32, _: u32) -> u64 {
    if operation != 0 {
        return 0;
    }
    let manifest = r##"{
        "api": 1,
        "id": "wasm-forest",
        "name": "Forest",
        "version": "1.0",
        "description": "Calm green colors for the light and dark modes.",
        "hosts": [],
        "theme": {
            "dark": {
                "background": "#0d1512",
                "surface": "#16211d",
                "raised": "#243530",
                "text": "#dfe9e3",
                "muted": "#aebfb6",
                "accent": "#8fdcb4",
                "on_accent": "#00391f",
                "tone": "#1f4d38",
                "mint": "#234a52",
                "on_mint": "#a9e6f2",
                "berry": "#54402a",
                "on_berry": "#ffdcb8"
            },
            "light": {
                "background": "#f5fbf5",
                "surface": "#e8f1ea",
                "raised": "#dbe7de",
                "text": "#17201b",
                "muted": "#4f5f56",
                "accent": "#1f6b47",
                "on_accent": "#ffffff",
                "tone": "#c3ecd3",
                "mint": "#c4e8ef",
                "on_mint": "#0f4a55",
                "berry": "#fbdfc2",
                "on_berry": "#6b3f12"
            }
        }
    }"##;
    (manifest.as_ptr() as u64) << 32 | manifest.len() as u64
}
