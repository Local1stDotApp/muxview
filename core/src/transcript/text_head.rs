// Port of agent/transcript/TextHead.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G1

use crate::prelude::*;
use std::io::Read;

/// The start of a text file that is too long to show whole. Equal when the
/// bytes and the flag are (Kotlin compares the array's content too).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextHead {
    pub data: Vec<u8>,
    /// True when the file goes on past `data`.
    pub truncated: bool,
}

impl TextHead {
    /// Reads at most `limit` bytes and closes the stream. A longer file gives
    /// its head, cut where a line or at least a character ends, instead of
    /// failing.
    ///
    /// Blocking. Kotlin also stops when its thread is interrupted; Rust
    /// threads have no such flag, so a caller that must stop it gives a
    /// stream whose `read` fails.
    pub fn read(mut stream: impl Read, limit: i32) -> Result<TextHead> {
        let mut out: Vec<u8> = Vec::new();
        let mut buffer = vec![0u8; 64 * 1024];
        // One byte past the limit tells a longer file from one that just fits.
        while out.len() as i64 <= limit as i64 {
            let want = (buffer.len() as i64).min(limit as i64 + 1 - out.len() as i64) as usize;
            let n = match stream.read(&mut buffer[..want]) {
                Ok(n) => n,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(AgentError::io(error.to_string())),
            };
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buffer[..n]);
        }
        if out.len() as i64 <= limit as i64 {
            return Ok(TextHead {
                data: out,
                truncated: false,
            });
        }
        // `bytes.copyOf(limit)`: the JVM refuses a negative size with the
        // number as its message.
        if limit < 0 {
            return Err(AgentError::other(limit.to_string()));
        }
        out.truncate(limit as usize);
        Ok(TextHead {
            data: Self::cut_at_boundary(&out),
            truncated: true,
        })
    }

    /// Drops a broken tail: back to the last line end when that keeps at
    /// least half of the text, otherwise off a UTF-8 character split by the
    /// cut.
    pub fn cut_at_boundary(data: &[u8]) -> Vec<u8> {
        let window = (data.len() / 2).max(1);
        if let Some(newline) = data.iter().rposition(|&byte| byte == 0x0A) {
            if data.len() - newline <= window {
                return data[..newline + 1].to_vec();
            }
        }
        let mut end = data.len();
        let mut back = 0;
        while end > 0 && back < 4 {
            let byte = data[end - 1];
            if byte & 0x80 == 0 {
                break;
            }
            end -= 1;
            back += 1;
            if byte & 0xC0 == 0xC0 {
                break;
            }
        }
        // Only a sequence the cut left short is dropped; a whole one stays.
        if end < data.len() {
            let lead = data[end];
            if lead & 0xC0 == 0xC0 {
                let need = if lead & 0xE0 == 0xC0 {
                    2
                } else if lead & 0xF0 == 0xE0 {
                    3
                } else {
                    4
                };
                if data.len() - end >= need {
                    return data.to_vec();
                }
            }
        }
        data[..end].to_vec()
    }
}
