# Writing a Wavedot plugin

Wavedot accepts installable WebAssembly music sources and built-in Rust plugins. Use WebAssembly to share a single file across platforms. The native SDK also supports credentials, stations, lyrics and custom stream processing.

Native plugins can ship [translated labels](LOCALIZATION.md#plugin-authors) beside their Rust sources. The optional `Plugin::locales` method keeps display text separate from the stable field keys and values.

## Installable WebAssembly sources

Build the [sample radio source](../examples/wasm/radio.rs) from the project root.

```sh
rustup target add wasm32-unknown-unknown
mkdir -p dist
rustc --edition 2021 --target wasm32-unknown-unknown --crate-type cdylib \
  -C opt-level=s -C panic=abort -C strip=symbols examples/wasm/radio.rs -o dist/SampleRadio.wasm
rustc --edition 2021 --target wasm32-unknown-unknown --crate-type cdylib \
  -C opt-level=s -C panic=abort -C strip=symbols examples/wasm/desk.rs -o dist/Desk.wasm
rustc --edition 2021 --target wasm32-unknown-unknown --crate-type cdylib \
  -C opt-level=s -C panic=abort -C strip=symbols examples/wasm/theme.rs -o dist/Forest.wasm
sha256sum dist/SampleRadio.wasm dist/Desk.wasm dist/Forest.wasm
```

Open **Settings → Plugins → Add plugin**, select the file and review the host list before installing. Open the arrow next to **Sample Radio** in **Sources** and play **Groove Salad**. This example connects to a third-party public stream only during playback. It filters searches locally.

Give your plugin its own stable ID starting with `wasm-`. Distribute the compiled file and publish its checksum through a trusted channel. Reusing an installed ID prompts for replacement and preserves its enabled state. Built-in IDs cannot be replaced. Removing a source leaves playlist and favorite references intact. Reinstalling a plugin with matching IDs and keys restores access.

### Interface extensions

The [Desk example](../examples/wasm/desk.rs) works without network access. Install it and open **Listening desk** from Library. The [radio example](../examples/wasm/radio.rs) adds a separate panel to Now playing.

Use `Manifest.panels` in Rust or the optional `panels` array in WebAssembly metadata. A panel adds an entry at a slot and opens a screen composed of ordered blocks.

```json
{
  "id": "evening",
  "label": "Evening player",
  "slot": "library",
  "blocks": ["player", "timer", "queue", "favorites"]
}
```

- Slots are `library`, `settings`, `player`, `track` and `artist`.
- Blocks are `player`, `timer`, `queue`, `favorites`, `recent`, `artists`, `search` and `catalog`. Omitted or empty blocks default to the catalog. An optional `description` appears above the blocks.
- The client renders the controls and handles user actions. The module receives no library content, credentials, DOM access or executable script slot. A catalog receives the panel ID. Native plugins implement `Plugin::panel` and may paginate with the cursor. Native labels may use `panel.<id>.label` and `panel.<id>.description` in plugin catalogs.
- WebAssembly panels use unique IDs following field key rules. A module can declare up to 16 panels with each block used once per panel. Labels are limited to 100 bytes and descriptions to 512 bytes. For a UI-only module use `hosts: []`, no live or search capability, and a theme or explicit blocks without catalogs.

### Color themes

The [theme example](../examples/wasm/theme.rs) recolors the whole interface without network access. Change its ID, name and colors to make your own.

Use `Manifest.theme` in Rust or the optional `theme` object in WebAssembly metadata. It has a `light` and a `dark` palette. Each palette applies in its own mode, and colors you leave out keep their default.

```json
"theme": {
  "dark": { "background": "#0d1512", "text": "#dfe9e3", "accent": "#8fdcb4", "on_accent": "#00391f" }
}
```

| Color | Used for |
|---|---|
| `background`, `surface`, `raised` | Page, navigation and player, cards and controls |
| `text`, `muted` | Primary and secondary text |
| `accent`, `on_accent`, `tone` | Main buttons, their content, selected items |
| `mint`, `on_mint`, `berry`, `on_berry` | The two extra tile and cover colors with their content |

- Colors use the `#rrggbb` form. A module with an unknown color name, another format or no colors at all is rejected.
- Enabling the plugin applies the theme, and disabling or removing it restores the default colors. With several enabled themes, the first one by plugin ID applies.
- An accent the listener picks in Appearance replaces `accent`, `on_accent` and `tone`. The black background option replaces the three background colors in dark mode.
- A theme can be the only feature of a module with `hosts: []`. Keep text readable against each background, since the client does not correct contrast.

### WebAssembly API 1

Provide a wasm32 binary with no imports, a single exported `memory`, and the two functions below. Each call runs in a fresh interpreter instance. The module has no WASI, filesystem, native plugin settings or direct network access.

- `buffer() -> i32` returns the offset at which Wavedot writes the input followed by any response bytes. Reserve up to 1024 bytes for the input and another 512 KiB if requesting HTTP data.
- `wavedot(operation: i32, input_length: i32, response_length: i32) -> i64` returns the output offset in the high 32 bits and its byte length in the low 32 bits. Return zero for failure. All text is UTF-8. Each output must fit in 512 KiB.

| Operation | Input | Result |
|---|---|---|
| 0 | Empty | JSON metadata as shown in the example |
| 1 | Empty | JSON array of tracks for Library |
| 2 | Search term | JSON array of matching tracks when search is enabled |
| 3 | Track key | Plain HTTPS audio URL |
| 4 | Panel ID | JSON array of tracks for a declared catalog panel |

Metadata requires `api` equal to 1, `id`, `name`, `version`, `description` and `hosts` with one to eight exact lowercase DNS names for a network source. UI-only modules use the empty list described above. The optional booleans `live` and `search` default to false. IDs use lowercase ASCII letters, digits and hyphens, up to 64 bytes including the prefix. Each list may have up to 200 tracks. Provide a stable string `key` and `title`, optionally `artist` and integer `duration` in seconds. Each string may use up to 512 bytes.

For operations 1–4, a result such as `GET https://music.example.org/catalog` requests a single HTTP GET. The host calls operation 11, 12, 13 or 14 with the original input followed by the raw response bytes. Return the final result from this second call. Requests and playback use HTTPS on port 443 with an exact host match, DNS address filtering and redirects disabled. Only declare sites you need. The host can load sections automatically, and plugins with search enabled can receive search terms.

A file may be up to 1 MiB. Up to 128 modules can be installed. The interpreter limits each invocation to 8 MiB of linear memory and five million fuel units. The host verifies the saved file hash on startup and skips damaged modules. A checksum alone cannot establish authorship.

## Built-in Rust plugins

A built-in plugin is a standalone Rust library that exports `pub fn plugin() -> Box<dyn Plugin>`. The client builds the same set of packages for desktop and Android. The only integration point is the dependency list in [client/bundle/Cargo.toml](../client/bundle/Cargo.toml).

## First plugin

The [working example](../examples/hello/src/lib.rs) adds a Library section containing one track. Copy its directory and change the package name in its Cargo.toml, the stable manifest ID and the display strings. To try the example as shipped, add this line under `[dependencies]` in the bundle.

```toml
plugin-hello = { path = "../../examples/hello" }
```

Run `cargo run -p wavedot` from the client root to update Cargo.lock. In **Settings → Sources** open **My source**, enter a public HTTPS audio URL and choose **Save & enable**. Open **My recordings** in Library. Disable the plugin to hide its section. Saved references become playable again when the same ID and keys are restored.

## Extract or remove a service

Move the package directory unchanged to a Git repository, include the appropriate license and publish it where Cargo can fetch it. Replace the single path entry in the bundle. This example uses placeholders for your URL and full commit hash.

```toml
plugin-hello = { git = "https://example.org/music/hello.git", rev = "<full commit hash>" }
```

The dependency key starts with `plugin-`. The crate uses the default Rust library name. The bundle build script generates the factory list for both shells. Removing the line drops that dependency and its registration. Removing every plugin entry leaves device playback available. Refresh the lockfile with `cargo check -p wavedot-bundle`, review the diff and commit Cargo.lock.

Packages request `wavedot-plugin-api = "0.1"`. Until the SDK is published, the client's root Cargo patch supplies the local SDK to path and Git dependencies alike. To test a separate repository on its own, point Cargo at a checkout of this branch.

```sh
cargo test --config 'patch.crates-io.wavedot-plugin-api.path="/absolute/path/to/Wavedot/core/plugin-api"'
```

Use `python3 scripts/test-extraction.py` from the Wavedot root to verify a build without a plugins directory and builds pinned to independent local Git repositories for the example and each bundled package under `plugins/`. The fixture expects each in-tree folder to match the manifest ID and the crate name to be `plugin-<id>`.

## Contract

- Use [Manifest::new](../core/plugin-api/src/manifest.rs) for API version 1. IDs and field keys use 1–64 lowercase ASCII letters, digits or hyphens. The host reserves `device`. Keep IDs and track keys stable across releases.
- `load` validates configuration asynchronously. Mark credentials with `Field::secret()`. Only public settings are written to the library. Do not put credentials in artwork, labels, keys or ordinary settings.
- Declare the features you implement. Search, sections, screens, liked tracks and track actions use `list` with the corresponding [Query](../core/plugin-api/src/lib.rs). Both section and screen use `Query::Section`. Return `Page.next` for another page of search results. The current likes importer expects a single complete result.
- Return `Track::new(key, title, artist)` with optional duration in seconds and a public HTTPS cover without credentials, query or fragment. The host assigns the source ID.
- Resolve expiring playback URLs in `resolve`. Use `Stream::remote` and supply optional headers, MIME type or a transform that accepts an absolute byte offset. Use HTTPS for sensitive data. The local proxy forwards byte ranges.
- A lyrics provider can return plain text or timestamped LRC. Implement `like` when advertising remote likes. The host handles favorites independently.
- UI contributions use the manifest. The client owns layout, interaction and navigation. No plugin-specific UI code is needed.

## Connection settings

A native plugin can implement `Plugin::network_route` to validate settings and select `NetworkRoute::System` (default), `Direct` or `Proxy`. Enable the SDK's `socks` feature for SOCKS support. Use `ctx.http` for all provider requests. The host applies the same route to audio tickets and retains separate streaming timeouts. To route public covers with the plugin, return trusted exact hostnames from `Plugin::artwork_hosts`. Custom routes then fetch covers over HTTPS on port 443 with redirects disabled. The WebAssembly network policy remains separate.

Use `Field::before_login()` for connection settings that must be visible before device authorization. Use `Field::when(key, value)` to show an optional field for a specific choice. Validate conditional requirements in the plugin. Hidden settings may retain their saved values.

## Device authorization

Set `Manifest.device_login` to a [DeviceLogin](../core/plugin-api/src/login.rs) with the key of a required secret field and a public HTTPS verification URL. Implement `start_login` to request a short-lived code and `poll_login` to exchange the private device code. Return `LoginResult::Authorized` with the access token and a display name after verifying the account. The host checks the new context through `load` before activating it.

Wavedot shows the user code, opens the provider in the system browser and polls at the requested interval. The private code and token stay on the Rust side. Changing settings, cancelling or replacing a login invalidates outstanding attempts. Remembered device sessions are saved in a separate per-plugin file. Signing out clears that file and the secret field. Never put personal tokens or local build credentials into a plugin repository.

## Stations

Set `Manifest.station` to the card title and implement `Plugin::station` to return a new [Station](../core/plugin-api/src/station.rs). The host supplies recent plays followed by previously recommended tracks from the same source, with duplicates removed. Keep provider session IDs and batch metadata inside the station. Implement `next` to return a nonempty batch. Wavedot requests more tracks when there are at most three left, including the current track.

Use `Field::tuning()` on public settings that listeners can change from the card. Saving these preferences starts a new station. The optional `feedback` method receives playback starts, skips and completions with the track key and position in seconds. Feedback is best effort. Settings changes invalidate station handles. The queue, public preferences and a bounded recommendation history survive a restart. Live provider handles expire with the process.

## Cross-source recommendations

Set `Manifest.station`, return a `MixScope` from `Plugin::mix_scope` and implement `Plugin::recommend` to rank music across sources. See [the standalone wave plugin](../plugins/wave/src/lib.rs). A mixer uses the existing station batch route. Playback stays with the original source and provider feedback stays with provider stations.

`MixInput` contains deduplicated candidates, a library prefix length, favorites including unavailable sources, recent tracks and queue context, a round counter and a fresh seed. Return ordered `MediaId` values. The host resolves these against the candidate set, drops duplicates and unknown IDs, rechecks source revisions, then returns at most 30 items. The bundled ranker chooses up to eight. A ranking model can use the same contract.

`MixScope::Library` needs no catalog requests. `MixScope::Discovery` can add a page from an enabled non-live plugin that declares `Manifest.discovery` and provides a section. Catalogs take turns. A section receives only its own pagination cursor. Provide a stable, non-secret cursor of at most 1024 bytes. If the ranker returns an empty list, the host can advance through up to four pages within an eight-second catalog request budget. A missing cursor restarts pagination. The host stops on a repeated cursor and remembers progress across exhausted batches when history is enabled.

## Trust and installation

Only build reviewed packages and pin remote revisions. Plugins are native code with the same privileges as Wavedot. The manifest controls feature discovery and presentation. It provides no sandbox. **Disable** hides contributions and blocks new playback through the registry. To remove code from an executable, remove the dependency and rebuild. The file picker accepts the WebAssembly API above. Native plugins are linked at build time.
