//! Random ids: session ids the core picks for an agent, and the names that
//! keep one upload apart from another.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering};

/// The 16 bytes of a random version 4 UUID.
pub fn random_uuid_bytes() -> [u8; 16] {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // No random source at all: std's randomly keyed hasher over a
        // counter and the clock still keeps two names apart.
        static CALLS: AtomicU64 = AtomicU64::new(0);
        for half in bytes.chunks_mut(8) {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u64(CALLS.fetch_add(1, Ordering::Relaxed));
            hasher.write_i64(crate::time::now_millis());
            half.copy_from_slice(&hasher.finish().to_le_bytes());
        }
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    bytes
}

/// A random version 4 UUID in lowercase hex with its dashes.
pub fn random_uuid() -> String {
    let hex: String = random_uuid_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_uuids_are_version_4_and_differ() {
        let first = random_uuid();
        let parts: Vec<&str> = first.split('-').collect();
        assert_eq!(
            [8, 4, 4, 4, 12].as_slice(),
            parts.iter().map(|part| part.len()).collect::<Vec<_>>()
        );
        assert!(parts[2].starts_with('4'));
        assert!(parts[3].starts_with(['8', '9', 'a', 'b']));
        assert!(
            first
                .bytes()
                .all(|byte| byte == b'-' || byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        );
        assert_ne!(first, random_uuid());
    }
}
