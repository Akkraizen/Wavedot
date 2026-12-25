# Wavedot

<img src="docs/assets/wavedot-icon.svg" width="104" alt="Wavedot">

Wavedot is a modular music player. The `wavedot-riir` branch is a Rust experiment based on the client at `3c181e9`. It keeps the Wavedot visual identity and the plugin-first design. The Kotlin client, Hub and update services remain on `main`.

## Try it

Start in **Library**. Import a file, play it, tap the heart and add it to a playlist. Imported audio is copied into the app's music directory, up to 512 MiB per file. Title, artists, album, duration and the embedded cover come from the file's tags. Files without tags fall back to the `Artist - Title.ext` name. Decoder support depends on the platform.

Open a track menu and choose **Edit details** to change the title, artists or artwork. Edits overlay the source metadata, and **Restore original** brings it back. Use the menus of playlists and playlist tracks to reorder them. The main client also accepts dragging and artwork pasted from the clipboard. Artwork can be PNG, JPEG, WebP or GIF up to 20 MB and is copied into the app's `artwork` directory.

Open **Sources** from Library or Settings. The search field stays visible while you scroll. Filter by enabled, disabled or installed plugins, select a name for settings, use the arrow to open a catalog or station, or flip the switch next to a plugin to enable or disable it. The choice survives a restart. Tap the plugin name to configure it. An enabled plugin can still need account setup. A plugin can add a section, a destination, search results, a track action, favorites or lyrics. The default distribution includes Wavedot Wave, Audius, Internet radio, Yandex Music, Subsonic and LRCLIB. Network services can change and require live verification. Search terms go to the selected providers. All-source searches query four services at a time. Choose **Search more sources** to include the next group. A visible remote section can make requests automatically.

**Settings → Interface language** follows the system by default. Choose English or Русский to override it. Option lists support arrow keys, Home, End, typing, Enter and Escape on desktop. On mobile, tap an option or use Back to dismiss the bottom sheet.

Drag the wave to seek in a track. The wave stops moving when playback pauses. On desktop, click the speaker to mute or restore the last nonzero volume. Moving the slider above zero also restores sound.

Snowflakes are on by default. Turn them off in **Settings → Appearance → Snowflakes**. Reduced motion in Wavedot or the system hides the snow and stops the wave animation.

In **Settings → Appearance → Accent animation**, keep the selected color, cycle through hues with **Slow drift** or select **To the beat** to react to bass hits. Reduced motion in Wavedot or the system pauses both effects. The app suspends analysis when playback pauses or the window is hidden.

Desktop beat mode uses Web Audio. Android asks for microphone permission when you select beat mode. Its Visualizer is attached to the player's own audio session. The app does not open the microphone, store samples or send audio analysis to a server. If the device lacks this effect, choose Slow drift. Static colors and Slow drift require no audio permission.

### Explore your library

Favorites, playlists, device tracks, artist pages, history and search results use wide cards with the cover on the left. Select a card to play that track and continue through the displayed songs in order. Select the current card again to pause or resume. The artist, heart and menu have separate controls. Use the list or grid button in the header to change the layout across these screens. This preference is also available under **Settings → Appearance → Compact lists**. The queue stays in rows.

**Artists** groups tracks across favorites, device files, playlists, the queue and recent listening. Tap an artist under a track title or in Now playing. Choose a contributor when the source provides separate credits. **Find tracks on a service** sends the artist name to the chosen service and filters the results by credit. Namesakes can share a page. **History** lets you filter the last 50 distinct tracks. **Stats** ranks tracks and artists and shows playback by source across the last 200 starts recorded on this device. Replays count separately. Resuming a paused track does not add another start. Older recent tracks have no inferred play counts.

In **Settings → Library & privacy**, choose the startup screen, start searches on the device, hide recent music or online sections, turn off remote artwork and pause or clear listening history. Clearing history also resets stats. The saved queue, favorites and playlists remain available. Providers can still receive playback events.

In **Settings → Appearance**, choose colors, true black in dark mode, round covers, compact track rows and reduced motion. In **Settings → Playback**, control automatic advancement, the Previous button and saved playback position. The sleep timer is also available from **Now playing**. Use 5–90 minutes or stop at the end of the current non-live track. Changing tracks cancels the end-of-track timer. Timers apply to the current session.

### Wavedot Wave

Tap **Wavedot Wave** in Library. **Discovery** is the default. It draws from enabled music catalogs, currently Audius, and prioritizes artists outside your saved music and recent listening. Catalog requests use the provider cursor. Ranking and duplicate checks run on this device. The client never uploads your library for discovery.

Discovery skips tracks in the library, favorites, upcoming queue, recent listening and recent wave recommendations. It checks both source IDs and normalized artist and title pairs. The wave can return fewer than eight tracks. It reports an unavailable or exhausted catalog if no new music can be found.

Use the sliders to select **Unheard in my library** to search device files and playlists instead. This mode also skips favorites and recent tracks. Remote tracks still need their original provider for playback. Existing explicit library mode selections are preserved.

Up to 200 recommendations per station and catalog cursors are stored with the library on this device. Clearing history removes this state. Pausing history stops updates. Older tracks can resurface outside the history window. There is no cloud storage or cross-device synchronization.

### Install a source

Go to **Settings → Plugins → Add plugin**. Choose a Wavedot `.wasm` file, check the author’s published SHA-256 and the requested websites, then tap **Install**. Find it in **Sources → Installed**. The first three enabled catalog sections are also shown in Library. Use the same button to replace it with a new version. Tap its name to remove it. A plugin can also [recolor the interface](docs/PLUGINS.md#color-themes) while it is enabled. Only install modules from authors you trust.

[Build the sample radio and interface plugins](docs/PLUGINS.md#installable-webassembly-sources) with Rust. The same file runs on desktop and Android.

### Sign in to Yandex Music

In **Settings → Sources**, enable **Yandex Music** and tap the plugin name. Choose **Sign in**, copy the short code and open the verification link in a browser. Enter the code and approve access on the provider's page. Return to Wavedot to see the account name and imported favorites. Use **Import favorites** to retry a failed import. You can cancel at any time before approval.

**Stay signed in on this device** is checked by default. This saves the account name and token in a separate, unencrypted `yandex-music.session` file in the application data directory (owner-only permissions on Unix, private app storage on Android). Uncheck it for a temporary session. **Sign out** removes the local session while retaining sound quality and saved tracks. Disabling a plugin keeps its account settings.

For a build with device authorization, supply the application's OAuth client secret via `WAVEDOT_YANDEX_CLIENT_SECRET` at build time or put the value alone in the untracked file `plugins/yandex-music/device-secret.local`. Set `WAVEDOT_YANDEX_CLIENT_ID` to override the default device client ID. These values are compiled into the binary. Only use a client intended for distribution. A checkout without the client secret falls back to manual entry of a session-only OAuth token.

If Yandex Music returns a different recording, the plugin checks the catalog for an alternate ID. If neither ID matches, it requests a full MP3 and checks its estimated duration against the catalog before playback. This fallback can reduce quality and add startup time. If the check fails, the player reports that it could not open the track.

### Choose a connection for Yandex Music

Open **Settings → Sources → Yandex Music → Connection**. You can set this before signing in. Save the change or choose **Sign in** to apply it. The selection only affects Yandex Music. It covers device authorization requests, search, favorites, My Wave, audio and supported covers. The verification page opens in your browser and uses its connection.

- **System / VPN** follows the normal network route. This is the default.
- **RU · SOCKS5** uses `socks5h://127.0.0.1:2081` for both requests and name resolution. Configure a local SOCKS inbound on this device and route its tag to Direct in Throne. This requires an existing Russian connection. Wavedot does not start the proxy or fall back to the VPN if it stops.
- **Direct** disables application proxies. On Linux, Wavedot also tries to bind to the default IPv4 gateway interface when you apply the setting or launch the app. A VPN can still capture connections, especially on Android. This mode requires an existing Russian connection to give you a Russian IP.
- **Custom proxy** accepts a trusted HTTP, HTTPS, SOCKS5 or SOCKS5H proxy address such as `socks5h://127.0.0.1:1080`. Use SOCKS5H for proxy-side DNS. The address is saved in the library. Credentials, query strings and paths are rejected. If the proxy fails, requests fail without retrying over the system route.

Changing source settings stops current playback for that source. Start the track or station again after saving.

### My Wave

Open **Library → My Wave** to start a personalized Yandex Music station. Tap the card again to pause or resume. The sliders let you choose a mood, music selection and language. Choose **Play** to save those preferences and start a fresh station.

Wavedot sends recent Yandex Music track IDs and station playback events to Yandex Music. The queue fills automatically as you listen. Playing a different list or clearing the queue ends the station. After restarting Wavedot you can resume the saved queue or tap the card to start a new station.

### Other connections

Subsonic accepts an HTTPS server URL, username and password. **Save & enable** checks the account and imports liked tracks. Manually entered secret fields stay in memory until forgotten or the process exits. Other settings, library data and queue position are stored in `library.json`. Local favorites and remote likes are managed independently.

[Write a plugin or remove the entire bundle](docs/PLUGINS.md) · [Localization](docs/LOCALIZATION.md) · [Architecture](docs/ARCHITECTURE.md) · [Roadmap](TODO.md)

## Desktop

Use current stable Rust. On Linux install a C toolchain, pkg-config, GTK 3 and WebKitGTK 4.1 development packages, plus GStreamer codecs for your audio formats. Windows and macOS share the Wry entry point and still need platform testing.

```sh
cargo run --locked -p wavedot
```

When a system tray is available, closing the window keeps playback running. Click the Wavedot icon to hide or restore the window. Right-click for playback controls or **Quit Wavedot**. On Linux, the panel needs a StatusNotifier host. Starting Wavedot again on the same Linux desktop brings the existing window forward.

To make the release build available as `wavedot` in a Linux shell with `~/.local/bin` on its path, run these commands once from the repository root. Rebuild after source changes to update the linked executable.

```sh
cargo build --locked --release -p wavedot
mkdir -p "$HOME/.local/bin"
ln -s "$PWD/target/release/wavedot" "$HOME/.local/bin/wavedot"
```

Data lives under the platform local data directory in `space.wavedot.riir`. On Linux this normally resolves to `~/.local/share/space.wavedot.riir`.

### Slint client

`client/native` draws the whole interface with Slint and plays audio without a WebView. It uses the same host, plugins and translations as the main client, including search, playlists, history, stats, stations, lyrics, sign-in and themes.

```sh
cargo run -p wavedot-native
cargo run -p wavedot-native -- ~/Music
```

The optional argument adds a folder, with its subfolders, to the device list for that run. The client shares its data directory with the WebView client, so close one before opening the other.

On Windows the tray menu follows the light or dark app theme. On Windows 11 the system title bar and border follow it too. The window keeps its native frame, so snapping, the system menu, shadows and resizing are unchanged. Windows 10 only switches the title bar between light and dark.

It plays MP3, FLAC, AAC and ALAC in M4A, Vorbis and WAV from files and streams. Opus is not supported yet. Linux builds also need the ALSA and Fontconfig development packages, and file dialogs use the desktop portal. Media keys and Android are not covered.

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
python3 scripts/check-locales.py
cargo fmt --all --check
rustfmt --edition 2021 --check plugins/*/src/*.rs examples/*/src/*.rs examples/wasm/*.rs
cargo test --locked --workspace
python3 scripts/test-extraction.py
npm install --no-save --package-lock=false linkedom@0.18.13
node scripts/test-ui.cjs
```

Licensed under [GPLv3](LICENSE).
