use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=WAVEDOT_EXPECT_PLUGINS");
    let file = fs::read_to_string("Cargo.toml").unwrap();
    let manifest = file.parse::<toml::Table>().unwrap();
    let mut names: Vec<_> = manifest["dependencies"]
        .as_table()
        .unwrap()
        .keys()
        .filter(|n| n.starts_with("plugin-"))
        .collect();
    names.sort();
    let mut generated = String::from("vec![");
    for name in names {
        assert!(name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
        generated.push_str(&format!("{}::plugin(),", name.replace('-', "_")));
    }
    generated.push(']');
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("plugins.rs"),
        generated,
    )
    .unwrap();
}
