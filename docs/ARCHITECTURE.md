# Client architecture

| Layer | Responsibility |
|---|---|
| `core/model` | Serializable media IDs, tracks, playlists, favorites and queue transitions. The caller supplies randomness for shuffle. |
| `core/plugin-api` | Public traits, manifests, queries, HTTP context and stream contract |
| `plugins/*` | Independent Rust libraries. Each owns its protocol, parsing and settings. |
| `client/bundle` | Build-time composition. Cargo dependencies select the plugin factories. |
| `client/host` | Registry, configuration, local files, persistence, HTTP API and audio proxy |
| `client/host/src/modules` | WebAssembly validation, metered execution, approved HTTPS hosts, installation and restoration |
| `client/ui` | Shared HTML, CSS and JavaScript. Material 3 Expressive styling, touch feedback, reduced motion, navigation rail and compact navigation |
| `client/desktop` | Tao manages the window and tray events. The Wry WebView decodes audio and supplies localized tray labels. |
| `client/android` | Rust JNI entry point and Java bindings for WebView, file picker, media session and foreground playback service |
| `client/native` | Prototype window drawn by Slint. Uses the model queue directly and plays local files through Symphonia and CPAL, with no host or WebView. |

The shell supplies the data directory and plugin factories to the host. The host binds a random loopback port and serves the embedded interface under an unpredictable per-process path. No external web server or front-end build is needed. Navigation stays on that page.

The UI sends commands to the Rust model. The host persists the updated snapshot before returning it. Library references contain a stable source ID and a provider key. Removing the source leaves these references intact. The built-in device source handles imported files even in a build with zero plugins. It reads tags with Lofty and keeps an in-memory index keyed by file name, size and modification time, so an unchanged file is read once per process. Embedded covers are stored in `covers/` under a name derived from their content, so an album's tracks share one file.

The host loads each plugin with its own settings, checks capabilities and stamps returned tracks with its ID. Playback resolves a key to a stream on demand. The decoder sees a local ticket. Signed URLs, request headers and optional byte transforms live on the host. Reconfiguring a source invalidates its tickets and pending resolutions. A maximum of eight tickets are retained for media range requests.

Android sends playback events with a generation number so delayed events from an old track can be ignored. The media service handles audio focus, wake locks and transport controls. Advancing the queue currently needs the WebView. Swiping the app away stops playback.

The station host keeps provider sessions in memory. A cross-source mix delegates ranking to a plugin using the SDK's MixInput and MediaId contract. The local snapshot stores recent recommendations and catalog cursors separately from listening counts and the queue. History controls apply to both kinds of station. Cloud ranking or remote persistence would require an explicit data sharing policy and a backend. Neither is enabled.

The legacy Hub and update protocols are documented for future interoperability. This client uses a separate data directory and has no automatic migration or cloud sync.

The Slint prototype keeps the interface on the main thread. One thread scans the folder, another owns the audio device and receives commands over a channel. A timer reads the playback status and advances the queue. Each opened file gets a ticket so a late status from the previous track is ignored.
