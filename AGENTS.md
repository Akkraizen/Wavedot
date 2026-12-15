# Wavedot

- Write documentation in English. Keep code and configuration free of comments. Put explanations in Markdown.
- Run builds and heavy checks one at a time. Use at most two Cargo jobs by default.
- Keep the model free of UI, storage, platform and network dependencies. Keep all service behavior inside independent plugin packages. Plugins depend only on `wavedot-plugin-api`. Add generic capabilities at the API boundary. Do not branch by service in the host, model, UI or platform shells.
- Register plugins in `client/bundle/Cargo.toml` only. Follow [the plugin guide](docs/PLUGINS.md). Keep a local-only build working.
- Keep protocol changes additive. See [the protocol reference](docs/PROTOCOL.md).
- Add tests for behavior changes. Run the checks in the README. Update the architecture check for new layers. Keep TODO.md current.
- Centralize workspace dependency versions in the root Cargo.toml. Self-contained plugin packages specify their compatible SDK version.
- Keep dependencies GPLv3-compatible. Do not commit credentials, private signing keys, build outputs or assistant attribution.
