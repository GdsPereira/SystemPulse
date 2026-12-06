use pulse_tuner::startup::{decode_startup_approved_bytes, encode_startup_approved_bytes};

#[test]
fn startup_approved_binary_codec_roundtrip() {
    let enabled_bytes = encode_startup_approved_bytes(true);
    assert_eq!(enabled_bytes.len(), 12);
    assert!(decode_startup_approved_bytes(&enabled_bytes));

    let disabled_bytes = encode_startup_approved_bytes(false);
    assert_eq!(disabled_bytes.len(), 12);
    assert!(!decode_startup_approved_bytes(&disabled_bytes));

    // Windows 11 also uses 0x06 (enabled) and 0x07 (disabled)
    assert!(decode_startup_approved_bytes(&[0x06, 0, 0, 0]));
    assert!(!decode_startup_approved_bytes(&[0x07, 0, 0, 0]));
    assert!(decode_startup_approved_bytes(&[]));
}
