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
