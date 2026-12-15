# Wavedot

<img src="docs/assets/wavedot-icon.svg" width="104" alt="Wavedot">

Wavedot is a modular music player. The `wavedot-riir` branch is a Rust experiment based on the client at `3c181e9`. It keeps the Wavedot visual identity and the plugin-first design. The Kotlin client, Hub and update services remain on `main`.

## Try it

Start in **Library**. Import a file, play it, tap the heart and add it to a playlist. Imported audio is copied into the app's music directory, up to 512 MiB per file. Use `Artist - Title.ext` for display metadata. Decoder support depends on the platform.

Open **Settings** to enable or disable individual plugins. A plugin can add a section, a destination, search results, a track action, favorites or lyrics. The default distribution includes Audius, Internet radio, Yandex Music, Subsonic and LRCLIB. Network services can change and require live verification. Search terms go to the selected providers. A visible remote section can make requests automatically.

Yandex Music accepts an OAuth token. Subsonic accepts an HTTPS server URL, username and password. **Save & enable** checks the account and imports liked tracks into local favorites when supported. Removing a local heart and changing a remote like are separate actions. Secret settings stay in process memory until forgotten or the process exits. Re-enter them after a cold start. Other settings, library data and queue position are stored in `library.json`. Use **Forget** to clear plugin settings. It preserves saved tracks.

[Write a plugin or remove the entire bundle](docs/PLUGINS.md) · [Architecture](docs/ARCHITECTURE.md) · [Roadmap](TODO.md)

## Desktop

Use current stable Rust. On Linux install a C toolchain, pkg-config, GTK 3 and WebKitGTK 4.1 development packages, plus GStreamer codecs for your audio formats. Windows and macOS share the Wry entry point and still need platform testing.

```sh
cargo run --locked -p wavedot
```

Data lives under the platform local data directory in `space.wavedot.riir`. On Linux this normally resolves to `~/.local/share/space.wavedot.riir`.

## Android

The packaging script targets arm64 Android API 24+ from x86_64 Linux. Install a recent Android System WebView, JDK 17+, Android platform 36, Build Tools 36.0.0, NDK 27.0.12077973, OpenSSL and zip. The script uses `ANDROID_HOME` (default `~/Android/Sdk`) and `NDK_HOME` (default under the SDK).

```sh
rustup target add aarch64-linux-android
./scripts/android.sh
adb install -r dist/Wavedot-arm64.apk
```

This build uses application ID `space.wavedot.riir` and private app storage. The script generates a local signing key and password under `.signing/` on the first run. Keep both private and retain them to sign updates. Set `VERSION_CODE` when incrementing builds. The script verifies the signature and checks APK alignment.

## Checks

Run builds sequentially. Cargo uses two jobs by default. The extraction test uses Python 3.11+, Git and the Cargo cache populated by the workspace build. The DOM test uses Node.js and linkedom.

```sh
python3 scripts/check-architecture.py
cargo fmt --all --check
rustfmt --edition 2021 --check plugins/*/src/*.rs examples/*/src/*.rs
cargo test --locked --workspace
python3 scripts/test-extraction.py
npm install --no-save --package-lock=false linkedom@0.18.13
node scripts/test-ui.cjs
```

Licensed under [GPLv3](LICENSE).
