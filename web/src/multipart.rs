//! Ktor 3.6's multipart reader (`parseMultipart` in ktor-http-cio), which
//! the Kotlin server's uploads go through: the same boundary rules, part
//! header parsing, limits and failures, read as the body arrives.

use bytes::{Buf, Bytes, BytesMut};
use http_body::Body;
use http_body_util::BodyExt;
use muxview_core::kt;

use crate::utf8;

/// A failure of the reader itself. Ktor runs it as a coroutine of the call,
/// so its failure cancels the call: the server writes no answer and closes
/// the connection. The message is only logged.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut(pub String);

/// The longest line Ktor reads in a part's headers.
const LINE_LIMIT: usize = 8192;

/// How much may come before the first boundary.
const PREAMBLE_LIMIT: u64 = 8193;

/// Ktor's `parseBoundaryInternal`: CRLF, `--` and the `boundary` parameter
/// of `content_type`, or the message Ktor fails with. Read over UTF-16
/// units, as Kotlin's string is.
pub fn boundary(content_type: &str) -> Result<Vec<u8>, String> {
    let units: Vec<u16> = content_type.encode_utf16().collect();
    let Some(at) = find_boundary(&units) else {
        return Err(
            "Failed to parse multipart: Content-Type's boundary parameter is missing".to_string(),
        );
    };
    let mut bytes = b"\r\n--".to_vec();
    let mut put = |unit: u16| {
        if bytes.len() >= 74 {
            return Err(
                "Failed to parse multipart: boundary shouldn't be longer than 70 characters"
                    .to_string(),
            );
        }
        // Checked below to be seven-bit.
        bytes.push(unit as u8);
        Ok(())
    };
    // 0 before the value, 1 in a plain value, 2 in quotes, 3 after a backslash.
    let mut state = 0;
    for &unit in &units[at + 9..] {
        if unit > 0x7f {
            return Err(format!(
                "Failed to parse multipart: wrong boundary byte 0x{unit:x} - should be 7bit character"
            ));
        }
        let c = unit as u8;
        match state {
            0 => match c {
                b' ' => {}
                b'"' => state = 2,
                b';' | b',' => break,
                _ => {
                    state = 1;
                    put(unit)?;
                }
            },
            1 => {
                if matches!(c, b' ' | b',' | b';') {
                    break;
                }
                put(unit)?;
            }
            2 => match c {
                b'\\' => state = 3,
                b'"' => break,
                _ => put(unit)?,
            },
            _ => {
                put(unit)?;
                state = 2;
            }
        }
    }
    if bytes.len() == 4 {
        return Err("Empty multipart boundary is not allowed".to_string());
    }
    Ok(bytes)
}

/// Ktor's `findBoundary`: where `boundary=` starts as the first name of a
/// parameter, quoted values skipped.
fn find_boundary(units: &[u16]) -> Option<usize> {
    let starts_boundary = |at: usize| {
        let wanted = "boundary=".encode_utf16();
        units.len() >= at + 9
            && units[at..at + 9].iter().zip(wanted).all(|(&have, want)| {
                char::from_u32(u32::from(have))
                    .is_some_and(|c| kt::char_equals_ignore_case(c, char::from(want as u8)))
            })
    };
    // 0 the value, 1 a parameter's name, 2 its plain value, 3 quoted, 4 escaped.
    let mut state = 0;
    let mut name_length = 0;
    for (at, &unit) in units.iter().enumerate() {
        let c = char::from_u32(u32::from(unit)).unwrap_or('\u{FFFD}');
        match state {
            0 => {
                if c == ';' {
                    state = 1;
                    name_length = 0;
                }
            }
            1 => {
                if c == '=' {
                    state = 2;
                } else if c == ';' {
                    name_length = 0;
                } else if c == ',' {
                    state = 0;
                } else if c == ' ' {
                } else if name_length == 0 && starts_boundary(at) {
                    return Some(at);
                } else {
                    name_length += 1;
                }
            }
            2 => match c {
                '"' => state = 3,
                ',' => state = 0,
                ';' => {
                    state = 1;
                    name_length = 0;
                }
                _ => {}
            },
            3 => {
                if c == '"' {
                    state = 1;
                    name_length = 0;
                } else if c == '\\' {
                    state = 4;
                }
            }
            _ => state = 3,
        }
    }
    None
}

/// A part's headers, in order, as Ktor parsed them.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub headers: Vec<(String, String)>,
}

impl Part {
    /// The first header called `name`, compared as Ktor's header map does.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// How a part's body ends: at the next boundary, or after the length its
/// own `Content-Length` gives.
#[derive(Debug, Clone, Copy)]
enum Length {
    Boundary,
    Exact(u64),
}

/// The parts of a multipart body, read one at a time.
pub struct Multipart<B> {
    input: Input<B>,
    /// CRLF, `--` and the boundary: what ends a part's body.
    boundary: Vec<u8>,
    limit: u64,
    started: bool,
    finished: bool,
    unread: Option<Length>,
}

impl<B> Multipart<B>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: std::fmt::Display,
{
    /// `boundary` as [`boundary`] gives it; `limit` is Ktor's
    /// `formFieldLimit`, the most a part's body may hold.
    pub fn new(body: B, boundary: Vec<u8>, limit: u64) -> Multipart<B> {
        Multipart {
            input: Input::new(body),
            boundary,
            limit,
            started: false,
            finished: false,
            unread: None,
        }
    }

    /// The next part, its body still to read; `None` after the last.
    pub async fn next_part(&mut self) -> Result<Option<Part>, Cut> {
        if self.finished {
            return Ok(None);
        }
        // A part nobody read is dropped, as Ktor's release does.
        self.read(0).await?;
        let first = self.boundary[2..].to_vec();
        if !self.started {
            self.started = true;
            self.input
                .read_until(&first, PREAMBLE_LIMIT, &mut |_| {})
                .await?;
        }
        loop {
            if self.input.closed_for_read().await? || self.input.skip_if_found(b"--").await? {
                self.finish().await?;
                return Ok(None);
            }
            self.input.skip_if_found(b"\r\n").await?;
            // A part with nothing in it, not even headers.
            if self.input.skip_if_found(&first).await? {
                continue;
            }
            let Some(headers) = self.input.headers().await? else {
                return Err(Cut(
                    "Failed to parse multipart headers: unexpected end of stream".to_string(),
                ));
            };
            let part = Part { headers };
            // Ktor reads the length as soon as the headers are parsed.
            let length = match part.header("Content-Length") {
                None => Length::Boundary,
                Some(text) => {
                    let length = parse_dec_long(text)?;
                    if !(0..=self.limit as i64).contains(&length) {
                        return Err(Cut(format!(
                            "Multipart content length exceeds limit {length} > {}; limit is defined using 'formFieldLimit' argument",
                            self.limit
                        )));
                    }
                    Length::Exact(length as u64)
                }
            };
            self.unread = Some(length);
            return Ok(Some(part));
        }
    }

    /// Reads the current part's body to its end and gives its first `keep`
    /// bytes; the rest is read and dropped.
    pub async fn read(&mut self, keep: usize) -> Result<Vec<u8>, Cut> {
        let Some(length) = self.unread.take() else {
            return Ok(Vec::new());
        };
        let mut kept = Vec::new();
        let mut sink = |bytes: &[u8]| {
            let room = keep - kept.len();
            kept.extend_from_slice(&bytes[..room.min(bytes.len())]);
        };
        match length {
            Length::Boundary => {
                let boundary = self.boundary.clone();
                self.input
                    .read_until(&boundary, self.limit, &mut sink)
                    .await?;
            }
            Length::Exact(length) => {
                self.input.copy(length, &mut sink).await?;
                let boundary = self.boundary.clone();
                self.input.skip_if_found(&boundary).await?;
            }
        }
        Ok(kept)
    }

    /// After the last boundary: the line breaks, then the epilogue, which
    /// Ktor reads whole and drops.
    async fn finish(&mut self) -> Result<(), Cut> {
        self.finished = true;
        self.input.skip_if_found(b"\r\n").await?;
        self.input.skip_if_found(b"\r\n").await?;
        while self.input.available().await? {
            self.input.buffer.clear();
        }
        Ok(())
    }
}

/// Ktor's `parseDecLong`: plain digits, at most 19 of them.
fn parse_dec_long(text: &str) -> Result<i64, Cut> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let too_large = || Cut(format!("Invalid number {text}: too large for Long type"));
    if units.len() > 19 {
        return Err(too_large());
    }
    let mut result: i64 = 0;
    for (at, &unit) in units.iter().enumerate() {
        let digit = i64::from(unit) - 0x30;
        if !(0..=9).contains(&digit) {
            let shown = char::from_u32(u32::from(unit)).unwrap_or('\u{FFFD}');
            return Err(Cut(format!(
                "Invalid number: {text}, wrong digit: {shown} at position {at}"
            )));
        }
        result = result.wrapping_mul(10).wrapping_add(digit);
        if units.len() == 19 && result < 0 {
            return Err(too_large());
        }
    }
    Ok(result)
}

/// The request body as Ktor's channel reads it: bytes come in as the client
/// sends them, and `closed` is known once the last one is taken.
struct Input<B> {
    body: B,
    buffer: BytesMut,
    ended: bool,
}

impl<B> Input<B>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: std::fmt::Display,
{
    fn new(body: B) -> Input<B> {
        Input {
            body,
            buffer: BytesMut::new(),
            ended: false,
        }
    }

    /// Waits for more bytes, as `awaitContent` does: false once the body
    /// has ended.
    async fn more(&mut self) -> Result<bool, Cut> {
        while !self.ended {
            match self.body.frame().await {
                None => self.ended = true,
                Some(Err(error)) => return Err(Cut(error.to_string())),
                Some(Ok(frame)) => {
                    if let Ok(data) = frame.into_data()
                        && !data.is_empty()
                    {
                        self.buffer.extend_from_slice(&data);
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    /// `!exhausted() || awaitContent()`: whether a byte is there to read.
    async fn available(&mut self) -> Result<bool, Cut> {
        Ok(!self.buffer.is_empty() || self.more().await?)
    }

    /// Ktor's `isClosedForRead`, waiting where Ktor's channel would already
    /// know.
    async fn closed_for_read(&mut self) -> Result<bool, Cut> {
        Ok(!self.available().await?)
    }

    /// At least `count` bytes in the buffer, unless the body ends first.
    async fn want(&mut self, count: usize) -> Result<bool, Cut> {
        while self.buffer.len() < count {
            if !self.more().await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Ktor's `skipIfFound`.
    async fn skip_if_found(&mut self, bytes: &[u8]) -> Result<bool, Cut> {
        if !self.want(bytes.len()).await? || &self.buffer[..bytes.len()] != bytes {
            return Ok(false);
        }
        self.buffer.advance(bytes.len());
        Ok(true)
    }

    /// Ktor's `copyTo(out, limit)`: `limit` bytes, or fewer when the body
    /// ends first.
    async fn copy(&mut self, limit: u64, sink: &mut impl FnMut(&[u8])) -> Result<u64, Cut> {
        let mut left = limit;
        while left > 0 && self.available().await? {
            let count = (self.buffer.len() as u64).min(left) as usize;
            sink(&self.buffer[..count]);
            self.buffer.advance(count);
            left -= count as u64;
        }
        Ok(limit - left)
    }

    /// Ktor's `readUntil(pattern, out, limit, ignoreMissing = true)`, a KMP
    /// scan: what comes before `pattern` goes to `sink`, and `pattern` is
    /// read and dropped. The limit is checked where Ktor checks it, so a
    /// byte that breaks off a partial match passes unchecked.
    async fn read_until(
        &mut self,
        pattern: &[u8],
        limit: u64,
        sink: &mut impl FnMut(&[u8]),
    ) -> Result<u64, Cut> {
        let table = partial_match_table(pattern);
        let check = |read: u64, extra: u64| {
            if read + extra > limit {
                let shown = String::from_utf8_lossy(pattern).replace('\n', "\\n");
                return Err(Cut(format!(
                    "Limit of {limit} bytes exceeded while searching for \"{shown}\""
                )));
            }
            Ok(())
        };
        let mut read: u64 = 0;
        let mut matched = 0;
        let mut partial: Vec<u8> = Vec::new();
        'scan: while self.available().await? {
            // Up to the next byte that could start the pattern.
            while self.available().await? {
                match self.buffer.iter().position(|&byte| byte == pattern[0]) {
                    None => {
                        let count = self.buffer.len();
                        check(read, count as u64)?;
                        read += count as u64;
                        sink(&self.buffer);
                        self.buffer.clear();
                    }
                    Some(at) => {
                        check(read, at as u64)?;
                        read += at as u64;
                        sink(&self.buffer[..at]);
                        self.buffer.advance(at);
                        break;
                    }
                }
            }
            // A byte at a time while it matches.
            while self.available().await? {
                let byte = self.buffer[0];
                self.buffer.advance(1);
                if matched > 0 && byte != pattern[matched] {
                    let before = matched;
                    while matched > 0 && byte != pattern[matched] {
                        matched = table[matched - 1];
                    }
                    let retained = before - matched;
                    check(read, retained as u64)?;
                    read += retained as u64;
                    sink(&partial[..retained]);
                    partial.drain(..retained);
                    if matched == 0 && byte != pattern[0] {
                        sink(&[byte]);
                        read += 1;
                        continue 'scan;
                    }
                }
                matched += 1;
                if matched == pattern.len() {
                    return Ok(read);
                }
                partial.push(byte);
            }
        }
        // The body ended inside a partial match: it was content.
        read += partial.len() as u64;
        sink(&partial);
        Ok(read)
    }

    /// Ktor's `readLineStrictTo(out, limit)`: a line ends at LF or CRLF, a
    /// lone CR is part of it. `None` when the body has ended before it.
    async fn read_line(&mut self, limit: usize) -> Result<Option<Vec<u8>>, Cut> {
        if !self.available().await? {
            return Ok(None);
        }
        let mut line = Vec::new();
        while line.len() < limit && self.available().await? {
            let left = limit - line.len();
            let window = &self.buffer[..left.min(self.buffer.len())];
            if let Some(lf) = window.iter().position(|&byte| byte == b'\n') {
                let cr = usize::from(lf > 0 && window[lf - 1] == b'\r');
                line.extend_from_slice(&window[..lf - cr]);
                self.buffer.advance(lf + 1);
                return Ok(Some(line));
            }
            let count = window.len();
            if window[count - 1] == b'\r' {
                line.extend_from_slice(&window[..count - 1]);
                self.buffer.advance(count - 1);
                if self.crlf().await? {
                    return Ok(Some(line));
                }
                line.push(b'\r');
                self.buffer.advance(1);
            } else {
                line.extend_from_slice(window);
                self.buffer.advance(count);
            }
        }
        let read = line.len();
        if read == limit {
            if !self.available().await? {
                return Err(end_of_stream(read));
            }
            let next = self.buffer[0];
            if next == b'\n' {
                self.buffer.advance(1);
                return Ok(Some(line));
            }
            if next == b'\r' && self.crlf().await? {
                return Ok(Some(line));
            }
            return Err(Cut(format!("Line exceeds limit of {limit} bytes")));
        }
        Err(end_of_stream(read))
    }

    /// With a CR first in the buffer: takes it and an LF after it.
    async fn crlf(&mut self) -> Result<bool, Cut> {
        if self.want(2).await? && self.buffer[1] == b'\n' {
            self.buffer.advance(2);
            return Ok(true);
        }
        Ok(false)
    }

    /// Ktor's `parseHeaders` for one part: `None` when the body ends before
    /// its first line.
    async fn headers(&mut self) -> Result<Option<Vec<(String, String)>>, Cut> {
        // Every line so far, run together, as Ktor's messages quote them.
        let mut text = String::new();
        let mut headers = Vec::new();
        loop {
            let Some(line) = self.read_line(LINE_LIMIT).await? else {
                return Ok(None);
            };
            let line = utf8::kotlinx(&line);
            text.push_str(&line);
            let length = kt::utf16_len(&line);
            if length == 0 {
                break;
            }
            if length >= LINE_LIMIT {
                return Err(Cut("Header line length limit exceeded".to_string()));
            }
            headers.push(header(&line, &text)?);
        }
        if let Some((_, host)) = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("Host"))
        {
            if host.ends_with(':') {
                return Err(Cut(format!(
                    "Host header with ':' should contains port: {host}"
                )));
            }
            if host.contains(['/', '?', '#', '@']) {
                return Err(Cut(
                    "Host cannot contain any of the following symbols: [/, ?, #, @]".to_string(),
                ));
            }
        }
        Ok(Some(headers))
    }
}

fn end_of_stream(read: usize) -> Cut {
    Cut(format!(
        "Unexpected end of stream after reading {read} bytes"
    ))
}

/// One header line: Ktor's `parseHeaderName` and `parseHeaderValue`.
fn header(line: &str, text: &str) -> Result<(String, String), Cut> {
    let not_allowed = |c: char| {
        Cut(format!(
            "Character with code {} is not allowed in header names, \n{text}",
            u32::from(c) & 0xff
        ))
    };
    let Some((colon, _)) = line.char_indices().find(|&(at, c)| c == ':' && at != 0) else {
        // A delimiter before any colon fails first, as Ktor scans.
        if let Some((at, c)) = line.char_indices().find(|&(_, c)| delimiter(c)) {
            return Err(name_failed(at, c, not_allowed));
        }
        return Err(Cut(format!(
            "No colon in HTTP header in {line} in builder: \n{text}"
        )));
    };
    if let Some((at, c)) = line[..colon].char_indices().find(|&(_, c)| delimiter(c)) {
        return Err(name_failed(at, c, not_allowed));
    }
    let value = &line[colon + 1..];
    if let Some(c) = value.chars().find(|&c| c == '\r' || c == '\n') {
        return Err(not_allowed(c));
    }
    let value = value.trim_matches([' ', '\t']);
    Ok((line[..colon].to_string(), value.to_string()))
}

fn name_failed(at: usize, c: char, not_allowed: impl Fn(char) -> Cut) -> Cut {
    if c == ':' {
        Cut("Empty header names are not allowed as per RFC7230.".to_string())
    } else if at == 0 {
        Cut("Multiline headers via line folding is not supported since it is deprecated as per RFC7230.".to_string())
    } else {
        not_allowed(c)
    }
}

fn delimiter(c: char) -> bool {
    c <= ' ' || "\"(),/:;<=>?@[\\]{}".contains(c)
}

/// KMP's longest proper prefix that is also a suffix, for each length.
fn partial_match_table(pattern: &[u8]) -> Vec<usize> {
    let mut table = vec![0; pattern.len()];
    let mut length = 0;
    for at in 1..pattern.len() {
        while length > 0 && pattern[at] != pattern[length] {
            length = table[length - 1];
        }
        if pattern[at] == pattern[length] {
            length += 1;
        }
        table[at] = length;
    }
    table
}
