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
    let manifest = r#"{"api":1,"id":"wasm-desk","name":"Desk","version":"1.0","description":"Playback, queue, sleep timer and favorites in one view.","hosts":[],"panels":[{"id":"desk","label":"Listening desk","slot":"library","blocks":["player","queue","timer","favorites","recent"]}]}"#;
    (manifest.as_ptr() as u64) << 32 | manifest.len() as u64
}
