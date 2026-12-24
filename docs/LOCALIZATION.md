# Localization

English is the source language. Russian ships with the client. The system option uses the primary language of the WebView, with English as the fallback. An explicit selection is stored in the library. Switching languages reloads labels without restarting playback.

## Translating a string

Use a stable key in `client/ui/locales/en.json` and add the same key in `ru.json`. Call `tr('library.created', { name })` for a message containing `{name}`. Keep named placeholders intact and reorder them to fit the sentence. Messages are plain text. Keep track metadata, account names and user playlists unchanged.

Use `plural('tracks', n)` for counts. Provide `.one`, `.few`, `.many` and `.other` for both catalogs. English repeats the plural translation for categories it does not use. The client selects a form with Intl.PluralRules and falls back to `.other`.

The host still returns English status and error messages. The client looks up these strings using the English entries under `status.*`, `error.*` and `login.expired`. Keep the source values in sync with the Rust responses. Unrecognized errors pass through.

Native Android labels live in `client/android/res/values/strings.xml` and `values-ru/strings.xml`.

## Plugin authors

Native plugins can implement the optional `Plugin::locales` method. Return language codes paired with JSON strings embedded with `include_str!`. Keep the files in the plugin's own `src/locales` directory. The host includes the catalogs with the plugin view. Missing labels fall back to English and then to the manifest.

Use the manifest property name for `name`, `description`, `screen`, `section`, `station` or `action`. Use `field.<key>` for a field and `choice.<key>.<value>` for an option. Use optional `hint.<key>` or `hint.<key>.<value>` for field help or advice specific to the selected option. Translate only the display text. A saved option always uses the original value. Installable WebAssembly sources retain their supplied labels.

## Adding a language

1. Add the translated client JSON and Android resources. Include the new JSON in the host asset table in `client/host/src/routes.rs`.
2. Load it in `client/ui/i18n.js` and add its native name to the language menu. Allow its code in `core/model/src/library.rs` and the Android language bridge.
3. Add any additional plural categories to the catalogs and the checker. Native plugins may independently add support for the language.
4. Run `python3 scripts/check-locales.py` and `node scripts/test-ui.cjs`. Check the narrowest screens and option labels with a long translation.

## Future Crowdin project

The root `crowdin.example.yml` is a draft mapping for two-letter locales. It groups client JSON, native plugin JSON and Android string resources. No project, credentials or upload automation are configured. When a project is available, set English as the source, supply credentials outside the repository and verify the paths in a dry run. Check a sample export in a temporary directory, including two plugins with the same locale file name. Review the diff and run the local checks before merging any translation update.
