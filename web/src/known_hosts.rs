//! The host keys seen so far, in OpenSSH's `known_hosts` format, read and
//! written as sshj's `OpenSSHKnownHosts` does: a host seen for the first time
//! is trusted and written down; a host whose key changed is refused until its
//! line is removed. The file in the data folder is the same one earlier
//! versions of the server wrote, so keys they trusted stay trusted, and a
//! line written here reads the same there.

use crate::host_keys::{KeyType, base64, java_base64_decode, key_blob};
use hmac::{KeyInit, Mac};
use muxview_core::kt;
use regex::Regex;
use russh::keys::PublicKey;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The file, and the lock every write to it takes.
pub struct KnownHostsFile {
    path: PathBuf,
    lock: Mutex<()>,
}

impl KnownHostsFile {
    pub fn new(path: impl Into<PathBuf>) -> KnownHostsFile {
        KnownHostsFile {
            path: path.into(),
            lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What one connection checks the host's key against: the file as it
    /// reads now. Makes the data folder when it is missing.
    pub fn verifier(&self) -> KnownHosts {
        let _held = self
            .lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        KnownHosts::read(&self.path)
    }

    /// Checks `key` for `hostname`; a host no line names is written down and
    /// trusted. An error means the file could not be written.
    pub fn verify(
        &self,
        verifier: &KnownHosts,
        hostname: &str,
        port: i32,
        key: &PublicKey,
    ) -> std::io::Result<bool> {
        match verifier.check(hostname, port, key) {
            Check::Trusted => Ok(true),
            Check::Changed | Check::UnknownType => Ok(false),
            Check::Unknown(adjusted) => {
                let _held = self
                    .lock
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                // Read again first: another host may have been written down
                // since.
                let mut current = KnownHosts::read(&self.path);
                current.entries.push(Entry::Host(HostEntry::new(
                    None,
                    &adjusted,
                    KeyType::of(key),
                    key_blob(key),
                    Some(String::new()),
                )));
                current.write(&self.path)?;
                Ok(true)
            }
        }
    }
}

/// What a check of a host's key found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// A line for the host holds this key.
    Trusted,
    /// Lines for the host hold other keys of this type.
    Changed,
    /// No line names the host with a key of this type; the host as written
    /// down.
    Unknown(String),
    /// A key type sshj doesn't know, which it never trusts.
    UnknownType,
}

/// The lines of a `known_hosts` file, as sshj reads them.
#[derive(Debug, Clone, Default)]
pub struct KnownHosts {
    pub entries: Vec<Entry>,
}

impl KnownHosts {
    /// Reads `path`; a file that is missing or can't be read holds no lines.
    pub fn read(path: &Path) -> KnownHosts {
        match std::fs::read(path) {
            Ok(bytes) => KnownHosts::parse(&kt::string_from_utf8(&bytes)),
            Err(_) => KnownHosts::default(),
        }
    }

    pub fn parse(text: &str) -> KnownHosts {
        KnownHosts {
            entries: reader_lines(text)
                .into_iter()
                .filter_map(parse_entry)
                .collect(),
        }
    }

    /// `verify`, without its actions: what the lines say about the key.
    pub fn check(&self, hostname: &str, port: i32, key: &PublicKey) -> Check {
        let key_type = KeyType::of(key);
        if key_type == KeyType::Unknown {
            return Check::UnknownType;
        }
        let adjusted = adjust_hostname(hostname, port);
        let blob = key_blob(key);
        let mut applicable = false;
        for entry in &self.entries {
            if let Entry::Host(host) = entry
                && host.applies_to_type(key_type, &adjusted)
            {
                applicable = true;
                if host.verify(&blob) {
                    return Check::Trusted;
                }
            }
        }
        if applicable {
            Check::Changed
        } else {
            Check::Unknown(adjusted)
        }
    }

    /// `findExistingAlgorithms`: the key types the lines hold for the host, in
    /// file order and with repeats, which go first when the connection picks
    /// the host's key type.
    pub fn existing_algorithms(&self, hostname: &str, port: i32) -> Vec<String> {
        let adjusted = adjust_hostname(hostname, port);
        let mut found = Vec::new();
        for entry in &self.entries {
            let Entry::Host(host) = entry else { continue };
            if !host.matcher.matches(&adjusted) {
                continue;
            }
            if host.marker == Some(Marker::CertAuthority) {
                // Only the authority's type is known: every certificate type
                // may follow.
                found.extend(
                    KeyType::ALL
                        .into_iter()
                        .filter(|key_type| key_type.is_certificate())
                        .map(|key_type| key_type.name().to_string()),
                );
            } else {
                found.push(host.key_type.name().to_string());
            }
        }
        found
    }

    /// Writes every line back, each ended with a line feed.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let mut text = String::new();
        for entry in &self.entries {
            text.push_str(&entry.line());
            text.push('\n');
        }
        std::fs::write(path, text)
    }
}

/// `[host]:port` for a port other than 22, the host lowercased.
fn adjust_hostname(hostname: &str, port: i32) -> String {
    let lower = hostname.to_lowercase();
    if port != 22 {
        format!("[{lower}]:{port}")
    } else {
        lower
    }
}

/// `BufferedReader.readLine`: lines end at `\n`, `\r` or `\r\n`, and a last
/// line without an ending still counts.
fn reader_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\n' => {
                lines.push(&text[start..at]);
                start = at + 1;
            }
            b'\r' => {
                lines.push(&text[start..at]);
                if bytes.get(at + 1) == Some(&b'\n') {
                    at += 1;
                }
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    if start < bytes.len() {
        lines.push(&text[start..]);
    }
    lines
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    CertAuthority,
    Revoked,
}

impl Marker {
    fn text(self) -> &'static str {
        match self {
            Marker::CertAuthority => "@cert-authority",
            Marker::Revoked => "@revoked",
        }
    }

    fn from_text(text: &str) -> Option<Marker> {
        [Marker::CertAuthority, Marker::Revoked]
            .into_iter()
            .find(|marker| marker.text() == text)
    }
}

/// One line of the file.
#[derive(Debug, Clone)]
pub enum Entry {
    /// An empty line or a comment, kept as it is.
    Comment(String),
    /// A line sshj can't read, kept as it is.
    Bad(String),
    Host(HostEntry),
}

impl Entry {
    pub fn line(&self) -> String {
        match self {
            Entry::Comment(line) | Entry::Bad(line) => line.clone(),
            Entry::Host(host) => host.line(),
        }
    }
}

/// A line naming hosts and their key.
#[derive(Debug, Clone)]
pub struct HostEntry {
    pub marker: Option<Marker>,
    pub host_part: String,
    pub key_type: KeyType,
    /// The key's wire encoding, as sshj writes it back.
    pub key: Vec<u8>,
    pub comment: Option<String>,
    matcher: HostMatcher,
}

impl HostEntry {
    fn new(
        marker: Option<Marker>,
        host_part: &str,
        key_type: KeyType,
        key: Vec<u8>,
        comment: Option<String>,
    ) -> HostEntry {
        // A matcher the line can't make is a line sshj leaves out.
        let matcher = HostMatcher::new(host_part).unwrap_or(HostMatcher::Never);
        HostEntry {
            marker,
            host_part: host_part.to_string(),
            key_type,
            key,
            comment,
            matcher,
        }
    }

    fn applies_to_type(&self, key_type: KeyType, host: &str) -> bool {
        (self.key_type == key_type
            || (self.marker == Some(Marker::CertAuthority) && key_type.is_certificate()))
            && self.matcher.matches(host)
    }

    /// A revoked key never verifies, but another line for the host still can.
    fn verify(&self, blob: &[u8]) -> bool {
        self.key == blob && self.marker != Some(Marker::Revoked)
    }

    fn line(&self) -> String {
        let mut line = String::new();
        if let Some(marker) = self.marker {
            line.push_str(marker.text());
            line.push(' ');
        }
        line.push_str(&self.host_part);
        line.push(' ');
        line.push_str(self.key_type.name());
        line.push(' ');
        line.push_str(&base64(&self.key));
        if let Some(comment) = self
            .comment
            .as_deref()
            .filter(|comment| !comment.is_empty())
        {
            line.push(' ');
            line.push_str(comment);
        }
        line
    }
}

/// `EntryFactory.parseEntry`; `None` for a line sshj drops (a hashed host it
/// can't read).
fn parse_entry(line: &str) -> Option<Entry> {
    if line.is_empty() || line.starts_with('#') {
        return Some(Entry::Comment(line.to_string()));
    }
    let trimmed = crate::java::trim(line);
    let mut min_components = if trimmed.starts_with('@') { 4 } else { 3 };
    let split = crate::java::split_whitespace(trimmed, min_components + 1);
    if split.len() < min_components {
        return Some(Entry::Bad(line.to_string()));
    }
    let mut at = 0;
    let marker = Marker::from_text(split[0]);
    if marker.is_some() {
        at += 1;
    }
    let hostnames = split[at];
    at += 1;
    let type_name = split[at];
    at += 1;
    let mut key_type = KeyType::from_name(type_name);
    let key;
    let parts;
    if key_type != KeyType::Unknown {
        let decoded = java_base64_decode(split[at]).ok();
        at += 1;
        match decoded.and_then(|bytes| PublicKey::from_bytes(&bytes).ok()) {
            Some(parsed) => key = key_blob(&parsed),
            None => return Some(Entry::Bad(line.to_string())),
        }
        parts = split;
    } else if crate::java::parse_int(type_name).is_some() {
        // An SSH-1 line: bits, exponent and modulus in decimal.
        key_type = KeyType::Rsa;
        min_components += 1;
        let resplit = crate::java::split_whitespace(trimmed, min_components + 1);
        let numbers = resplit
            .get(at)
            .zip(resplit.get(at + 1))
            .and_then(|(e, n)| Some((decimal_magnitude(e)?, decimal_magnitude(n)?)));
        let Some((e, n)) = numbers else {
            return Some(Entry::Bad(line.to_string()));
        };
        at += 2;
        key = rsa_blob(&e, &n);
        parts = resplit;
    } else {
        return Some(Entry::Bad(line.to_string()));
    }
    let comment = parts.get(at).map(|comment| comment.to_string());
    let matcher = HostMatcher::new(hostnames)?;
    Some(Entry::Host(HostEntry {
        marker,
        host_part: hostnames.to_string(),
        key_type,
        key,
        comment,
        matcher,
    }))
}

/// A positive decimal number's big-endian bytes, without leading zeros.
fn decimal_magnitude(text: &str) -> Option<Vec<u8>> {
    let digits = text.strip_prefix('+').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut bytes: Vec<u8> = vec![0];
    for digit in digits.bytes() {
        let mut carry = u32::from(digit - b'0');
        for byte in bytes.iter_mut().rev() {
            let value = u32::from(*byte) * 10 + carry;
            *byte = (value & 0xff) as u8;
            carry = value >> 8;
        }
        while carry > 0 {
            bytes.insert(0, (carry & 0xff) as u8);
            carry >>= 8;
        }
    }
    let first = bytes.iter().position(|&b| b != 0)?;
    Some(bytes[first..].to_vec())
}

/// `ssh-rsa`'s wire encoding: its name, then the exponent and modulus as
/// mpints.
fn rsa_blob(e: &[u8], n: &[u8]) -> Vec<u8> {
    fn string(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        out.extend_from_slice(bytes);
    }
    fn mpint(out: &mut Vec<u8>, magnitude: &[u8]) {
        if magnitude.first().is_some_and(|&b| b & 0x80 != 0) {
            let mut padded = vec![0];
            padded.extend_from_slice(magnitude);
            string(out, &padded);
        } else {
            string(out, magnitude);
        }
    }
    let mut out = Vec::new();
    string(&mut out, b"ssh-rsa");
    mpint(&mut out, e);
    mpint(&mut out, n);
    out
}

/// sshj's `KnownHostMatchers`: which hosts a line's first field names.
#[derive(Debug, Clone)]
enum HostMatcher {
    Equal(String),
    Hashed {
        hash: String,
        salt: Option<Vec<u8>>,
        salt_text: String,
    },
    Any(Vec<HostMatcher>),
    Negate(Box<HostMatcher>),
    Wildcard(Option<Regex>),
    Never,
}

impl HostMatcher {
    /// `createMatcher`; `None` where sshj throws (a hashed host of another
    /// shape).
    fn new(entry: &str) -> Option<HostMatcher> {
        if entry.contains(',') {
            return crate::java::split(entry, ',')
                .into_iter()
                .map(HostMatcher::new)
                .collect::<Option<Vec<_>>>()
                .map(HostMatcher::Any);
        }
        if let Some(rest) = entry.strip_prefix('!') {
            return HostMatcher::new(rest).map(|inner| HostMatcher::Negate(Box::new(inner)));
        }
        if entry.starts_with("|1|") {
            let parts = crate::java::split(entry, '|');
            if parts.len() != 4 {
                return None;
            }
            let salt_text = parts[2].to_string();
            return Some(HostMatcher::Hashed {
                hash: entry.to_string(),
                salt: java_base64_decode(&salt_text).ok(),
                salt_text,
            });
        }
        if entry.contains('*') || entry.contains('?') {
            let pattern = format!(
                "^{}$",
                entry
                    .replace('[', "\\[")
                    .replace(']', "\\]")
                    .replace('.', "\\.")
                    .replace('*', ".*")
                    .replace('?', ".")
            );
            return Some(HostMatcher::Wildcard(Regex::new(&pattern).ok()));
        }
        Some(HostMatcher::Equal(entry.to_string()))
    }

    fn matches(&self, host: &str) -> bool {
        match self {
            HostMatcher::Equal(expected) => expected == host,
            HostMatcher::Hashed {
                hash,
                salt,
                salt_text,
            } => {
                // A salt that can't be decoded matches nothing.
                let Some(salt) = salt else { return false };
                let Ok(mut mac) = hmac::Hmac::<sha1::Sha1>::new_from_slice(salt) else {
                    return false;
                };
                mac.update(host.as_bytes());
                let hashed = format!("|1|{salt_text}|{}", base64(&mac.finalize().into_bytes()));
                hash == &hashed
            }
            HostMatcher::Any(matchers) => matchers.iter().any(|matcher| matcher.matches(host)),
            HostMatcher::Negate(inner) => !inner.matches(host),
            HostMatcher::Wildcard(pattern) => pattern
                .as_ref()
                .is_some_and(|pattern| pattern.is_match(host)),
            HostMatcher::Never => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_become_magnitudes() {
        assert_eq!(decimal_magnitude("65537").unwrap(), vec![0x01, 0x00, 0x01]);
        assert_eq!(decimal_magnitude("255").unwrap(), vec![0xff]);
        assert_eq!(decimal_magnitude("256").unwrap(), vec![0x01, 0x00]);
        assert!(decimal_magnitude("0").is_none());
        assert!(decimal_magnitude("-5").is_none());
    }

    #[test]
    fn lines_end_as_a_reader_ends_them() {
        assert_eq!(reader_lines("a\r\nb\rc\n"), ["a", "b", "c"]);
        assert_eq!(reader_lines("a\n\nb"), ["a", "", "b"]);
        assert!(reader_lines("").is_empty());
    }
}
