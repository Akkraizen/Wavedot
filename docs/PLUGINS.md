# Writing a Wavedot plugin

A plugin is a standalone Rust library that exports `pub fn plugin() -> Box<dyn Plugin>`. The client builds the same set of packages for desktop and Android. The only integration point is the dependency list in [client/bundle/Cargo.toml](../client/bundle/Cargo.toml).

## First plugin

The [working example](../examples/hello/src/lib.rs) adds a Library section containing one track. Copy its directory and change the package name in its Cargo.toml, the stable manifest ID and the display strings. To try the example as shipped, add this line under `[dependencies]` in the bundle.

```toml
plugin-hello = { path = "../../examples/hello" }
```

Run `cargo run -p wavedot` from the client root to update Cargo.lock. In Settings open **My source**, enter a public HTTPS audio URL and choose **Save & enable**. Open **My recordings** in Library. Disable the plugin to hide its section. Saved references become playable again when the same ID and keys are restored.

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
- `load` validates configuration asynchronously. Mark credentials with `Field::secret()`. Only public values are persisted. Do not put credentials in artwork, labels, keys or ordinary settings.
- Declare the features you implement. Search, sections, screens, liked tracks and track actions use `list` with the corresponding [Query](../core/plugin-api/src/lib.rs). Both section and screen use `Query::Section`. Return `Page.next` for another page of search results. The current likes importer expects a single complete result.
- Return `Track::new(key, title, artist)` with optional duration in seconds and a public HTTPS cover without credentials, query or fragment. The host assigns the source ID.
- Resolve expiring playback URLs in `resolve`. Use `Stream::remote` and supply optional headers, MIME type or a transform that accepts an absolute byte offset. Use HTTPS for sensitive data. The local proxy forwards byte ranges.
- A lyrics provider can return plain text or timestamped LRC. Implement `like` when advertising remote likes. The host handles favorites independently.
- UI contributions use the manifest. The client owns layout, interaction and navigation. No plugin-specific UI code is needed.

## Trust and installation

Only build reviewed packages and pin remote revisions. Plugins are native code with the same privileges as Wavedot. The manifest controls feature discovery and presentation. It provides no sandbox. **Disable** hides contributions and blocks new playback through the registry. To remove code from an executable, remove the dependency and rebuild. This experiment has no runtime downloader or binary plugin ABI.
