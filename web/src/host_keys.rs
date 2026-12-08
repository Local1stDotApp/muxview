//! Which host keys a connection accepts, as the Kotlin `HostKeys` in
//! `android/agent-ssh` decides with sshj: a pinned fingerprint, the key the
//! person trusted (`asking`), or the `known_hosts` file in the data folder.
//! Fingerprints are read and compared the way sshj's `FingerprintVerifier`
//! does, so a config that worked with the Kotlin server works here, and one
//! that failed fails with the same words.

use crate::known_hosts::KnownHostsFile;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use russh::keys::{Algorithm, EcdsaCurve, PublicKey};
use sha1::Digest;
use std::fmt;
use std::sync::Arc;

/// sshj's `KeyType`, by the names it writes into `known_hosts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyType {
    Rsa,
    Dsa,
    Ecdsa256,
    Ecdsa384,
    Ecdsa521,
    Ed25519,
    SkEcdsa,
    SkEd25519,
    RsaCert,
    DsaCert,
    Ed25519Cert,
    Ecdsa256Cert,
    Ecdsa384Cert,
    Ecdsa521Cert,
    Unknown,
}

impl KeyType {
    /// sshj's declaration order: a `@cert-authority` line names every
    /// certificate type in this order.
    pub const ALL: [KeyType; 15] = [
        KeyType::Rsa,
        KeyType::Dsa,
        KeyType::Ecdsa256,
        KeyType::Ecdsa384,
        KeyType::Ecdsa521,
        KeyType::Ed25519,
        KeyType::SkEcdsa,
        KeyType::SkEd25519,
        KeyType::RsaCert,
        KeyType::DsaCert,
        KeyType::Ed25519Cert,
        KeyType::Ecdsa256Cert,
        KeyType::Ecdsa384Cert,
        KeyType::Ecdsa521Cert,
        KeyType::Unknown,
    ];

    pub fn name(self) -> &'static str {
        match self {
            KeyType::Rsa => "ssh-rsa",
            KeyType::Dsa => "ssh-dss",
            KeyType::Ecdsa256 => "ecdsa-sha2-nistp256",
            KeyType::Ecdsa384 => "ecdsa-sha2-nistp384",
            KeyType::Ecdsa521 => "ecdsa-sha2-nistp521",
            KeyType::Ed25519 => "ssh-ed25519",
            KeyType::SkEcdsa => "sk-ecdsa-sha2-nistp256@openssh.com",
            KeyType::SkEd25519 => "sk-ssh-ed25519@openssh.com",
            KeyType::RsaCert => "ssh-rsa-cert-v01@openssh.com",
            KeyType::DsaCert => "ssh-dss-cert-v01@openssh.com",
            KeyType::Ed25519Cert => "ssh-ed25519-cert-v01@openssh.com",
            KeyType::Ecdsa256Cert => "ecdsa-sha2-nistp256-cert-v01@openssh.com",
            KeyType::Ecdsa384Cert => "ecdsa-sha2-nistp384-cert-v01@openssh.com",
            KeyType::Ecdsa521Cert => "ecdsa-sha2-nistp521-cert-v01@openssh.com",
            KeyType::Unknown => "unknown",
        }
    }

    /// `KeyType.fromString`: unknown names are [`KeyType::Unknown`].
    pub fn from_name(name: &str) -> KeyType {
        KeyType::ALL
            .into_iter()
            .find(|key_type| key_type.name() == name)
            .unwrap_or(KeyType::Unknown)
    }

    /// Whether this is a certificate type (sshj's `getParent() != null`).
    pub fn is_certificate(self) -> bool {
        matches!(
            self,
            KeyType::RsaCert
                | KeyType::DsaCert
                | KeyType::Ed25519Cert
                | KeyType::Ecdsa256Cert
                | KeyType::Ecdsa384Cert
                | KeyType::Ecdsa521Cert
        )
    }

    /// `KeyType.fromKey`.
    pub fn of(key: &PublicKey) -> KeyType {
        match key.algorithm() {
            Algorithm::Rsa { .. } => KeyType::Rsa,
            Algorithm::Dsa => KeyType::Dsa,
            Algorithm::Ecdsa { curve } => match curve {
                EcdsaCurve::NistP256 => KeyType::Ecdsa256,
                EcdsaCurve::NistP384 => KeyType::Ecdsa384,
                EcdsaCurve::NistP521 => KeyType::Ecdsa521,
            },
            Algorithm::Ed25519 => KeyType::Ed25519,
            Algorithm::SkEcdsaSha2NistP256 => KeyType::SkEcdsa,
            Algorithm::SkEd25519 => KeyType::SkEd25519,
            _ => KeyType::Unknown,
        }
    }
}

/// The key's SSH wire encoding, which every fingerprint hashes.
pub fn key_blob(key: &PublicKey) -> Vec<u8> {
    key.to_bytes().unwrap_or_default()
}

/// `SHA256:…`, as `ssh-keygen -lf` prints it.
pub fn sha256_fingerprint(key: &PublicKey) -> String {
    let digest = sha2::Sha256::digest(key_blob(key));
    format!("SHA256:{}", STANDARD_NO_PAD.encode(digest))
}

/// sshj's `SecurityUtils.getFingerprint`: the MD5 of the key as colon-separated
/// lowercase hex, which its "Could not verify" message names.
pub fn md5_fingerprint(key: &PublicKey) -> String {
    let digest = md5::compute(key_blob(key));
    digest
        .0
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Why a pinned fingerprint can't be used, in the words of the JVM exception
/// sshj throws for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintError(pub String);

impl fmt::Display for FingerprintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A pinned fingerprint, as sshj's `FingerprintVerifier.getInstance` reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fingerprint {
    /// `SHA1:` or `SHA256:` with the digest's bytes.
    Sha1(Vec<u8>),
    Sha256(Vec<u8>),
    /// Sixteen lowercase hex pairs, compared as text.
    Md5(String),
}

impl Fingerprint {
    pub fn parse(fingerprint: &str) -> Result<Fingerprint, FingerprintError> {
        if let Some(rest) = fingerprint.strip_prefix("SHA1:") {
            return java_base64_padded(rest).map(Fingerprint::Sha1);
        }
        if let Some(rest) = fingerprint.strip_prefix("SHA256:") {
            return java_base64_padded(rest).map(Fingerprint::Sha256);
        }
        let md5 = fingerprint.strip_prefix("MD5:").unwrap_or(fingerprint);
        if !is_md5(md5) {
            return Err(FingerprintError(format!(
                "Invalid MD5 fingerprint: {fingerprint}"
            )));
        }
        Ok(Fingerprint::Md5(md5.to_string()))
    }

    pub fn matches(&self, key: &PublicKey) -> bool {
        match self {
            Fingerprint::Sha1(expected) => {
                sha1::Sha1::digest(key_blob(key)).as_slice() == expected.as_slice()
            }
            Fingerprint::Sha256(expected) => {
                sha2::Sha256::digest(key_blob(key)).as_slice() == expected.as_slice()
            }
            Fingerprint::Md5(expected) => &md5_fingerprint(key) == expected,
        }
    }
}

/// `[0-9a-f]{2}+(:[0-9a-f]{2}+){15}+`, matched whole.
fn is_md5(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    parts.len() == 16
        && parts.iter().all(|part| {
            part.len() == 2
                && part
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

/// sshj pads a fingerprint with `=` to a multiple of four, then decodes it
/// with Java's basic decoder.
fn java_base64_padded(text: &str) -> Result<Vec<u8>, FingerprintError> {
    let mut padded = text.to_string();
    while !padded.encode_utf16().count().is_multiple_of(4) {
        padded.push('=');
    }
    java_base64_decode(&padded).map_err(FingerprintError)
}

/// `java.util.Base64.getDecoder().decode(String)`, with its failure messages.
/// The text goes in as ISO-8859-1 bytes, so a character it can't hold is `?`.
pub fn java_base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let src: Vec<u8> = text
        .encode_utf16()
        .map(|unit| u8::try_from(unit).unwrap_or(b'?'))
        .collect();
    if src.is_empty() {
        return Ok(Vec::new());
    }
    if src.len() < 2 {
        return Err("Input byte[] should at least have 2 bytes for base64 bytes".to_string());
    }
    let mut out = Vec::with_capacity(src.len() / 4 * 3 + 3);
    let mut bits: u32 = 0;
    let mut shift: i32 = 18;
    let mut at = 0;
    while at < src.len() {
        let byte = src[at];
        at += 1;
        let Some(value) = base64_value(byte) else {
            if byte == b'=' {
                let wrong_ending = (shift == 6
                    && (at == src.len() || {
                        at += 1;
                        src[at - 1] != b'='
                    }))
                    || shift == 18;
                if wrong_ending {
                    return Err("Input byte array has wrong 4-byte ending unit".to_string());
                }
                break;
            }
            return Err(format!(
                "Illegal base64 character {}",
                java_hex(byte as i8 as i32)
            ));
        };
        bits |= value << shift;
        shift -= 6;
        if shift < 0 {
            out.extend_from_slice(&[(bits >> 16) as u8, (bits >> 8) as u8, bits as u8]);
            shift = 18;
            bits = 0;
        }
    }
    match shift {
        6 => out.push((bits >> 16) as u8),
        0 => out.extend_from_slice(&[(bits >> 16) as u8, (bits >> 8) as u8]),
        12 => return Err("Last unit does not have enough valid bits".to_string()),
        _ => {}
    }
    if at < src.len() {
        return Err(format!(
            "Input byte array has incorrect ending byte at {at}"
        ));
    }
    Ok(out)
}

fn base64_value(byte: u8) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some(u32::from(byte - b'A')),
        b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// `Integer.toString(value, 16)`: a minus sign and the magnitude.
fn java_hex(value: i32) -> String {
    if value < 0 {
        format!("-{:x}", value.unsigned_abs())
    } else {
        format!("{value:x}")
    }
}

/// `Base64.getEncoder().encodeToString`.
pub fn base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// Which host keys a connection accepts.
#[derive(Clone)]
pub enum HostKeys {
    /// Only the key with this fingerprint, `SHA256:…` as `ssh-keygen -lf`
    /// prints it. Read when a connection starts, as sshj reads it.
    Pinned(String),
    /// The key the person trusted; without one, or with another key, the
    /// connection fails with [`UnknownHostKey`], which carries the key the
    /// host showed so the person can compare it and trust it.
    Asking(Option<String>),
    /// The keys written down in a `known_hosts` file: a host seen for the
    /// first time is trusted and written down, a changed key is refused.
    Known(Arc<KnownHostsFile>),
}

impl HostKeys {
    pub fn pinned(fingerprint: &str) -> HostKeys {
        HostKeys::Pinned(fingerprint.to_string())
    }

    pub fn asking(trusted: Option<&str>) -> HostKeys {
        HostKeys::Asking(trusted.map(str::to_string))
    }
}

/// The host showed a key no one trusted yet, or another key than the one
/// trusted. Kept out of the core's error type: only a client that asks the
/// person (`HostKeys::Asking`) gets it, from `SshHost::connect`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownHostKey {
    pub host: String,
    pub fingerprint: String,
    pub changed: bool,
}

impl fmt::Display for UnknownHostKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.changed {
            write!(
                f,
                "{} shows another host key: {}",
                self.host, self.fingerprint
            )
        } else {
            write!(
                f,
                "{} shows a host key not trusted yet: {}",
                self.host, self.fingerprint
            )
        }
    }
}

impl std::error::Error for UnknownHostKey {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_base64_fails_as_the_jvm_does() {
        assert_eq!(java_base64_decode("QQ==").unwrap(), b"A");
        assert_eq!(java_base64_decode("QQ").unwrap(), b"A");
        assert_eq!(
            java_base64_decode("AB=C").unwrap_err(),
            "Input byte array has wrong 4-byte ending unit"
        );
        assert_eq!(
            java_base64_decode("ABC=D===").unwrap_err(),
            "Input byte array has incorrect ending byte at 4"
        );
        assert_eq!(
            java_base64_decode("A===").unwrap_err(),
            "Last unit does not have enough valid bits"
        );
        assert_eq!(
            java_base64_decode("é===").unwrap_err(),
            "Illegal base64 character -17"
        );
        assert_eq!(
            java_base64_decode("Ā===").unwrap_err(),
            "Illegal base64 character 3f"
        );
    }
}
