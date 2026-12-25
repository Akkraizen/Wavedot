# Roadmap

## HIGH - P1/3

- Verify real service responses, sign-in, personalized station playback and feedback, long libraries and ranged playback using test accounts and recorded fixtures.
- Verify Yandex Music routing with a trusted remote proxy and Android VPN settings. Test switching Wi-Fi networks during playback.
- Check the Yandex Music MP3 fallback with tagged files, variable bitrates and short songs close in length to a substituted clip.
- Measure pause latency on Bluetooth headsets and Android devices with beat analysis enabled.
- Verify beat mode, permission denial and audio effect availability on Android devices. Test screen-off transitions, headset controls, file selection and activity recreation on Android hardware. Move queue advancement out of the WebView.
- Add publisher signatures, verified distribution and permission change summaries for WebAssembly source updates.
- Add system credential storage for opt-in session restoration.

## MEDIUM - P2/3

- Publish a versioned SDK and a standalone plugin test harness.
- Verify desktop playback, volume, mute, tray controls and packaging on Windows and macOS.
- Restore Hub sync, signed updates and opt-in migration from the Kotlin client.
- Evaluate discovery relevance, artist identity and alternate versions across catalogs. Design an opt-in cloud adapter once a service is available.
- Persist the local tag index between launches, remove covers of deleted files, and virtualize large track grids and lists.
- Restore track editing, custom artwork and playlist ordering, which a rebase dropped from the library commit.
- Test the Slint client, including its colored Windows title bar, on Windows and macOS and compare its memory, startup and accessibility with the WebView client. Add Opus decoding, media keys, AVIF covers and a guard against two clients sharing one data directory. Evaluate Android separately.

## LOW - P3/3

- Validate the Crowdin mapping with an export when a project is available.
- Add more theme and accessibility regression checks across window sizes.
