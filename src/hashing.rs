use sha2::{Digest, Sha256};

/// SHA-256 over `parts` joined with `"\0"`, as 64 lowercase hex chars.
pub fn sha256_hex(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            hasher.update(b"\0");
        }
        hasher.update(part.as_bytes());
    }
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Names the fence lines around untrusted text in a prompt. It is a hash of every fenced part, so
/// no part can hold a fence line of its own prompt.
pub fn fence_id(parts: &[&str]) -> String {
    sha256_hex(parts)[..16].to_string()
}

#[cfg(test)]
mod tests;
