# Client architecture

| Layer | Responsibility |
|---|---|
| `core/model` | Serializable media IDs, tracks, ordered playlists, track edits, favorites and queue transitions. The caller supplies randomness for shuffle. |
| `core/plugin-api` | Public traits, manifests, queries, HTTP context and stream contract |
| `plugins/*` | Independent Rust libraries. Each owns its protocol, parsing and settings. |
| `client/bundle` | Build-time composition. Cargo dependencies select the plugin factories. |
| `client/host` | Registry, configuration, local files, persistence, HTTP API and audio proxy |
| `client/host/src/modules` | WebAssembly validation, metered execution, approved HTTPS hosts, installation and restoration |
| `client/ui` | Shared HTML, CSS and JavaScript. Material 3 Expressive styling, touch feedback, reduced motion, navigation rail and compact navigation |
| `client/desktop` | Tao manages the window and tray events. The Wry WebView decodes audio and supplies localized tray labels. |
| `client/android` | Rust JNI entry point and Java bindings for WebView, file picker, media session and foreground playback service |
| `client/native` | Desktop client drawn by Slint. Starts the same host, calls its local API and plays files and streams through Symphonia and CPAL, with no WebView. |

The shell supplies the data directory and plugin factories to the host. The host binds a random loopback port and serves the embedded interface under an unpredictable per-process path. No external web server or front-end build is needed. Navigation stays on that page.

The UI sends commands to the Rust model. The host persists the updated snapshot before returning it. Library references contain a stable source ID and a provider key. Removing the source leaves these references intact. The built-in device source handles imported files even in a build with zero plugins. It reads tags with Lofty and keeps an in-memory index keyed by file name, size and modification time, so an unchanged file is read once per process. Embedded covers are stored in `covers/` under a name derived from their content, so an album's tracks share one file.

Track edits are an overlay keyed by media ID. The UI applies them wherever a track is drawn, so stored tracks keep their source metadata. Playlists have a stable ID, a manual order and an optional cover. Playlists saved by earlier builds as a name map are read and rewritten as an ordered list. Picked images go to `artwork/` under a random name. After each change the host deletes images that are no longer referenced. At startup it removes uploads that were never saved.

The host loads each plugin with its own settings, checks capabilities and stamps returned tracks with its ID. Playback resolves a key to a stream on demand. The decoder sees a local ticket. Signed URLs, request headers and optional byte transforms live on the host. Reconfiguring a source invalidates its tickets and pending resolutions. A maximum of eight tickets are retained for media range requests.

Android sends playback events with a generation number so delayed events from an old track can be ignored. The media service handles audio focus, wake locks and transport controls. Advancing the queue currently needs the WebView. Swiping the app away stops playback.

The station host keeps provider sessions in memory. A cross-source mix delegates ranking to a plugin using the SDK's MixInput and MediaId contract. The local snapshot stores recent recommendations and catalog cursors separately from listening counts and the queue. History controls apply to both kinds of station. Cloud ranking or remote persistence would require an explicit data sharing policy and a backend. Neither is enabled.

The legacy Hub and update protocols are documented for future interoperability. This client uses a separate data directory and has no automatic migration or cloud sync.

The Slint client keeps its state on the main thread in `core.rs`. Each action changes that state and describes the current screen again as a list of blocks. `page.rs` compares the blocks with the previous list and updates only changed rows, so scrolling and text input keep their place. The markup in `ui/` draws blocks and sends actions back through one callback. `shelf.rs` keeps the height of every block, so a screen creates only the blocks near the view while the scroll bar uses the real length. On Windows `frame.rs` colors the native title bar through DWM attributes, sets the tray menu theme through the undocumented `uxtheme.dll` ordinals 135 and 136 that `tao` also uses, and leaves the window frame to the system.

Requests, covers and streams run on a Tokio runtime. One thread owns the audio device and receives commands over a channel, and another opens each decoder. Each opened track gets a ticket so a late answer from the previous track is ignored. Streams are read through a bounded window and reopened with a range request after a distant seek. A timer reads the playback status, follows synced lyrics and saves the position.
