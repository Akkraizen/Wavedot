use jni::{
    objects::{JClass, JString},
    sys::jstring,
    JNIEnv,
};
use std::sync::OnceLock;
use tokio::runtime::Runtime;

static SERVER: OnceLock<Option<(Runtime, String)>> = OnceLock::new();

fn start(root: String) -> Option<(Runtime, String)> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .ok()?;
    let url = runtime
        .block_on(wavedot_host::start(root.into(), wavedot_bundle::plugins()))
        .ok()?;
    Some((runtime, url))
}

#[no_mangle]
pub extern "system" fn Java_space_wavedot_riir_MainActivity_startServer(
    mut env: JNIEnv,
    _: JClass,
    root: JString,
) -> jstring {
    let Ok(root) = env.get_string(&root) else {
        return std::ptr::null_mut();
    };
    SERVER
        .get_or_init(|| start(root.into()))
        .as_ref()
        .and_then(|(_, url)| env.new_string(url).ok())
        .map(JString::into_raw)
        .unwrap_or_default()
}
