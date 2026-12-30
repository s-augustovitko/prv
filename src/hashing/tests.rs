use super::*;

#[test]
fn matches_known_sha256() {
    assert_eq!(
        sha256_hex(&["abc"]),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn no_parts_hash_the_empty_string() {
    assert_eq!(
        sha256_hex(&[]),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(sha256_hex(&[]), sha256_hex(&[""]));
}

#[test]
fn parts_are_joined_with_a_nul_byte() {
    assert_eq!(sha256_hex(&["a", "b"]), sha256_hex(&["a\0b"]));
    assert_ne!(sha256_hex(&["ab"]), sha256_hex(&["a", "b"]));
}

#[test]
fn output_is_64_lowercase_hex_chars() {
    let hash = sha256_hex(&["anything"]);
    assert_eq!(hash.len(), 64);
    assert!(hash.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
}

#[test]
fn fence_id_is_short_and_changes_with_any_part() {
    let id = fence_id(&["a.rs", "+a"]);
    assert_eq!(id.len(), 16);
    for parts in [&["a.rs", "+b"][..], &["b.rs", "+a"], &["a.rs"], &[]] {
        assert_ne!(fence_id(parts), id, "{parts:?}");
    }
}
