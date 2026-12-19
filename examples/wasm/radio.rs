#![no_std]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

static mut INPUT: [u8; 1024] = [0; 1024];

#[no_mangle]
pub extern "C" fn buffer() -> *mut u8 {
    core::ptr::addr_of_mut!(INPUT).cast()
}

#[no_mangle]
pub extern "C" fn wavedot(operation: u32, length: u32, _: u32) -> u64 {
    if length > 1024 {
        return 0;
    }
    let input = unsafe { core::slice::from_raw_parts(buffer(), length as usize) };
    let tracks = r#"[{"key":"groove","title":"Groove Salad","artist":"SomaFM"}]"#;
    let result = match operation {
        0 => {
            r#"{"api":1,"id":"wasm-sample-radio","name":"Sample Radio","version":"1.1","panels":[{"id":"chill","slot":"player","blocks":["player","timer","catalog"],"label":"Chill radio","description":"An independent radio pick for the current queue."}],"description":"An independent streaming radio example.","live":true,"search":true,"hosts":["ice2.somafm.com"]}"#
        }
        1 => tracks,
        4 if input == b"chill" => tracks,
        2 if input.is_empty()
            || b"Groove Salad SomaFM"
                .windows(input.len())
                .any(|s| s.eq_ignore_ascii_case(input)) =>
        {
            tracks
        }
        2 => "[]",
        3 if input == b"groove" => "https://ice2.somafm.com/groovesalad-128-mp3",
        _ => return 0,
    };
    (result.as_ptr() as u64) << 32 | result.len() as u64
}
