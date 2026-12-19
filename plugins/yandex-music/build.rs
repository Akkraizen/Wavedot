fn main() {
    println!("cargo:rustc-check-cfg=cfg(local_device_secret)");
    println!("cargo:rerun-if-changed=device-secret.local");
    if std::path::Path::new("device-secret.local").is_file() {
        println!("cargo:rustc-cfg=local_device_secret");
    }
}
