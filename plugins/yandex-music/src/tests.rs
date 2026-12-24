use super::*;

#[test]
fn catalog_and_wrapped_favorites_share_a_key() {
    let v = json!({"id":123,"title":"Title","durationMs":94000,
        "artists":[{"name":"Alice"},{"name":"Bob"}],
        "albums":[{"coverUri":"example.test/art/%%"}]});
    let direct = track(&v);
    let wrapped = track(&json!({"track":v}));
    assert_eq!(direct.id.key, "123");
    assert_eq!(direct.id, wrapped.id);
    assert_eq!(wrapped.artist, "Alice, Bob");
    assert_eq!(wrapped.duration, Some(94));
    assert_eq!(
        wrapped.cover.as_deref(),
        Some("https://example.test/art/400x400")
    );
}

#[test]
fn seeking_to_a_partial_block_matches_continuous_playback() {
    let key = [29; 16];
    let clear: Vec<u8> = (0..=255).collect();
    let mut encoded = clear.clone();
    decrypt(&key, 0, &mut encoded).unwrap();
    assert_ne!(encoded, clear);
    for start in [0, 1, 15, 16, 17, 127] {
        let mut segment = encoded[start..start + 91].to_vec();
        decrypt(&key, start as u64, &mut segment).unwrap();
        assert_eq!(segment, clear[start..start + 91]);
    }
    assert!(decrypt(&key[..8], 0, &mut encoded).is_err());
}

#[test]
fn substituted_tracks_do_not_pass_the_identity_check() {
    assert!(!matches_track(
        &json!({"trackId":"99","realId":99,"preview":false}),
        "123"
    ));
    assert!(!matches_track(&json!({}), "123"));
    assert!(!matches_track(&json!({}), ""));
    assert!(matches_track(&json!({"realId":"123"}), "123"));
    let v = json!({"trackId":123,"codec":"flac","urls":["https://media.example.test/full"],"key":"00000000000000000000000000000000"});
    assert!(matches_track(&v, "123"));
    let audio = stream(&v).unwrap();
    assert_eq!(audio.mime, Some("audio/flac"));
    assert!(audio.transform.is_some());
}
