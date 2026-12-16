use crate::prelude::*;
use std::ops::Range;
use unicode_normalization::char::{decompose_canonical, decompose_compatible};
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

/// Find in a session's conversation: every place a word turns up, in the
/// title, the messages, the tool calls and their output, and the summaries
/// that replaced compacted parts. Matching ignores case, accents and
/// full/half width as Find on iOS does (Foundation's search), and takes whole
/// characters: spec/find/cases.json has the rules.
pub struct TranscriptSearch;

/// Where a match is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TranscriptSearchPlace {
    Title,
    /// `SessionTranscript::entries[index]`.
    Entry {
        index: i32,
    },
    /// A message sent from here that the log does not have yet.
    Outgoing {
        index: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TranscriptSearchMatch {
    pub place: TranscriptSearchPlace,
    /// The match's number within its place, from 0, in reading order.
    pub occurrence: i32,
}

impl TranscriptSearch {
    /// The text a place is searched in, as the conversation shows it: a tool
    /// call by its name and argument.
    pub fn text(entry: &SessionTranscriptEntry) -> String {
        match &entry.kind {
            SessionTranscriptEntryKind::Tool { name } if entry.text.is_empty() => name.clone(),
            SessionTranscriptEntryKind::Tool { name } => format!("{name}  {}", entry.text),
            _ => entry.text.clone(),
        }
    }

    /// Every match, in reading order. An empty or blank query finds nothing.
    /// `outgoing` is usually empty.
    pub fn matches(
        query: &str,
        transcript: &SessionTranscript,
        outgoing: &[String],
    ) -> Vec<TranscriptSearchMatch> {
        Self::matches_in(
            query,
            transcript.title.as_deref(),
            &transcript.entries,
            outgoing,
        )
    }

    /// The same, over the entries a screen shows.
    pub fn matches_in(
        query: &str,
        title: Option<&str>,
        entries: &[SessionTranscriptEntry],
        outgoing: &[String],
    ) -> Vec<TranscriptSearchMatch> {
        let needle = Self::needle(query);
        if needle.is_empty() {
            return Vec::new();
        }
        let mut found = Vec::new();
        let mut add = |place: TranscriptSearchPlace, text: &str| {
            for occurrence in 0..Self::folded_ranges(&needle, text).len() {
                found.push(TranscriptSearchMatch {
                    place: place.clone(),
                    occurrence: occurrence as i32,
                });
            }
        };
        if let Some(title) = title {
            add(TranscriptSearchPlace::Title, title);
        }
        for (index, entry) in entries.iter().enumerate() {
            add(
                TranscriptSearchPlace::Entry {
                    index: index as i32,
                },
                &Self::text(entry),
            );
        }
        for (index, text) in outgoing.iter().enumerate() {
            add(
                TranscriptSearchPlace::Outgoing {
                    index: index as i32,
                },
                text,
            );
        }
        found
    }

    pub fn count(needle: &str, text: &str) -> i32 {
        Self::ranges(needle, text).len() as i32
    }

    /// Where `needle` sits in `text`, for highlighting what a row shows, in
    /// UTF-16 units as on the screens.
    pub fn ranges(needle: &str, text: &str) -> Vec<Range<i32>> {
        let folded = Self::needle(needle);
        if folded.is_empty() || text.is_empty() {
            return Vec::new();
        }
        Self::folded_ranges(&folded, text)
    }

    /// The match to show first: the last one at or before `near`, so Find
    /// opens near what the reader was looking at, or else the newest.
    pub fn start_index(
        matches: &[TranscriptSearchMatch],
        near: Option<&TranscriptSearchPlace>,
    ) -> Option<i32> {
        if matches.is_empty() {
            return None;
        }
        let Some(near) = near else {
            return Some(matches.len() as i32 - 1);
        };
        let limit = Self::order(near);
        Some(
            matches
                .iter()
                .rposition(|found| Self::order(&found.place) <= limit)
                .map_or(0, |at| at as i32),
        )
    }

    /// The match after (or before) `current`, wrapping around the ends.
    pub fn step(current: i32, delta: i32, count: i32) -> i32 {
        if count <= 0 {
            return 0;
        }
        (current + delta).rem_euclid(count)
    }

    fn order(place: &TranscriptSearchPlace) -> i64 {
        match place {
            TranscriptSearchPlace::Title => -1,
            TranscriptSearchPlace::Entry { index } => *index as i64,
            TranscriptSearchPlace::Outgoing { index } => 1_000_000_000 + *index as i64,
        }
    }

    // ---- Folding ----

    /// The words looked for, folded: trimmed, and composed first, so a needle
    /// pasted as a letter and its mark finds the letter.
    fn needle(query: &str) -> String {
        let trimmed = query.trim();
        if trimmed.is_ascii() {
            return trimmed.to_ascii_lowercase();
        }
        Self::fold(&trimmed.nfc().collect::<String>()).text
    }

    /// `needle` is already folded. Matches do not overlap, as Find's do not,
    /// and take whole characters of the text: never half of ß or ﬁ, nor the カ
    /// of ガ.
    fn folded_ranges(needle: &str, text: &str) -> Vec<Range<i32>> {
        if needle.is_empty() || text.is_empty() {
            return Vec::new();
        }
        let haystack = Self::fold(text);
        let length = needle.chars().count();
        let mut found = Vec::new();
        let mut from = 0;
        while let Some(at) = haystack.text[from..].find(needle) {
            let at = from + at;
            // `find` stops only where a character starts.
            let first = haystack.offsets.partition_point(|&offset| offset < at);
            let last = first + length - 1;
            if haystack.starts_character(first) && haystack.ends_character(last) {
                found.push(haystack.starts[first]..haystack.ends[last]);
                from = at + needle.len();
            } else {
                from = at + haystack.text[at..].chars().next().map_or(1, char::len_utf8);
            }
        }
        found
    }

    fn fold(text: &str) -> TranscriptSearchFolded {
        let mut folded = TranscriptSearchFolded {
            text: String::with_capacity(text.len()),
            offsets: Vec::with_capacity(text.len()),
            starts: Vec::with_capacity(text.len()),
            ends: Vec::with_capacity(text.len()),
        };
        let mut index = 0i32;
        for c in text.chars() {
            let next = index + c.len_utf16() as i32;
            let before = folded.starts.len();
            fold_character(c, &mut |out| {
                folded.offsets.push(folded.text.len());
                folded.text.push(out);
                folded.starts.push(index);
                folded.ends.push(next);
            });
            // A mark of its own belongs to the letter before it: a match that
            // ends on that letter takes it along.
            if folded.starts.len() == before
                && let Some(end) = folded.ends.last_mut()
            {
                *end = next;
            }
            index = next;
        }
        folded
    }
}

/// A text with case, accents and width taken out, and for each of its
/// characters the span of the original it came from, in UTF-16 units.
struct TranscriptSearchFolded {
    text: String,
    /// Where each character starts in `text`, in bytes.
    offsets: Vec<usize>,
    starts: Vec<i32>,
    ends: Vec<i32>,
}

impl TranscriptSearchFolded {
    /// Whether the character at `at` is the first of what one character of
    /// the original folded to (ß gives two): those share their start.
    fn starts_character(&self, at: usize) -> bool {
        at == 0 || self.starts[at - 1] != self.starts[at]
    }

    fn ends_character(&self, at: usize) -> bool {
        at + 1 == self.starts.len() || self.starts[at + 1] != self.starts[at]
    }
}

/// What one character of a text folds to, which is nothing for a mark Find
/// ignores.
fn fold_character(c: char, push: &mut impl FnMut(char)) {
    if c.is_ascii() {
        push(c.to_ascii_lowercase());
        return;
    }
    // Han characters fold to themselves: the common case in Chinese text,
    // without the lookups.
    if matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}') {
        push(c);
        return;
    }
    // The spaces that differ from the plain one only in width or in not
    // breaking a line, as on iOS.
    if matches!(
        c,
        '\u{A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    ) {
        push(' ');
        return;
    }
    if is_ignored_mark(c) {
        return;
    }
    if is_nfc_quick(std::iter::once(c)) == IsNormalized::Yes {
        fold_letter(c, push);
        return;
    }
    // A character that NFC takes apart (the ohm sign, ਫ਼ as ਫ and its mark)
    // folds as those parts.
    for (at, part) in std::iter::once(c).nfc().enumerate() {
        if at == 0 || !is_ignored_mark(part) {
            fold_letter(part, push);
        }
    }
}

/// Full- and half-width forms, and numbers written with digits (², ①, ½),
/// read as their compatibility forms; other compatibility forms (™, …) stay
/// as they are, as on iOS. ﬁ comes apart in case folding.
fn fold_letter(c: char, push: &mut impl FnMut(char)) {
    if matches!(c, '\u{FF00}'..='\u{FFEF}') || (c.is_numeric() && has_compatible_digits(c)) {
        decompose_compatible(c, |part| fold_decomposed(part, push));
    } else {
        fold_decomposed(c, push);
    }
}

fn has_compatible_digits(c: char) -> bool {
    let mut digits = false;
    decompose_compatible(c, |part| digits |= part.is_ascii_digit());
    digits
}

/// `c` taken apart: a Latin, Greek or Cyrillic letter drops its accents (≠
/// too, an equals sign with a stroke), and a Devanagari or Bengali letter its
/// nukta, as on iOS. Other letters keep theirs: ガ is not カ, nor أ ا. A
/// Korean syllable comes apart into the letters it is spelled with.
fn fold_decomposed(c: char, push: &mut impl FnMut(char)) {
    // A canonical decomposition is at most four characters long.
    let mut parts = ['\0'; 4];
    let mut count = 0;
    decompose_canonical(c, |part| {
        parts[count] = part;
        count += 1;
    });
    let parts = &parts[..count];
    let strip = parts[0] < '\u{530}'
        || parts
            .iter()
            .any(|&part| part == '\u{93C}' || part == '\u{9BC}');
    for &part in parts {
        if !(strip && is_ignored_mark(part)) {
            case_fold(part, push);
        }
    }
}

/// Full case folding, as on iOS: ß is ss, ς is σ, ﬁ is fi. Lower, upper and
/// lower again reach the same classes, but for Turkish ı, which stays a letter
/// of its own.
fn case_fold(c: char, push: &mut impl FnMut(char)) {
    if c == 'ı' {
        push(c);
        return;
    }
    for lower in c.to_lowercase() {
        for upper in lower.to_uppercase() {
            for folded in upper.to_lowercase() {
                push(folded);
            }
        }
    }
}

/// A mark of its own that Find ignores, as Find on iOS does: the basic
/// plane's non-spacing marks but the vowel signs and viramas of Devanagari,
/// Bengali and Gujarati, and the kana voicing marks, which change the letter.
fn is_ignored_mark(c: char) -> bool {
    is_non_spacing_mark(c) && !in_ranges(KEPT_MARKS, c as u32)
}

pub(crate) fn in_ranges(ranges: &[(u32, u32)], code: u32) -> bool {
    let at = ranges.partition_point(|&(_, last)| last < code);
    ranges.get(at).is_some_and(|&(first, _)| first <= code)
}

/// The non-spacing marks Find on iOS keeps, found by asking Foundation about
/// each one (macOS 27): first and last of each run.
#[rustfmt::skip]
const KEPT_MARKS: &[(u32, u32)] = &[
    (0x093A, 0x093A), (0x0941, 0x0948), (0x094D, 0x094D), (0x0955, 0x0957), (0x0962, 0x0963),
    (0x09C1, 0x09C4), (0x09CD, 0x09CD), (0x09E2, 0x09E3), (0x0AC1, 0x0AC5), (0x0AC7, 0x0AC8),
    (0x0ACD, 0x0ACD), (0x0AE2, 0x0AE3), (0x3099, 0x309A), (0xA8FF, 0xA8FF),
];

/// Whether `c` is a non-spacing mark (Unicode category Mn), for the basic
/// plane only: Foundation lets the marks beyond it through in some places and
/// not others, so they count everywhere.
fn is_non_spacing_mark(c: char) -> bool {
    let code = c as u32;
    code <= 0xFFFF && in_ranges(NON_SPACING_MARKS, code)
}

/// The non-spacing marks (general category Mn), as JDK 25 (Unicode 16) has
/// them: first and last of each run.
#[rustfmt::skip]
pub(crate) const NON_SPACING_MARKS: &[(u32, u32)] = &[
    (0x0300, 0x036F), (0x0483, 0x0487), (0x0591, 0x05BD), (0x05BF, 0x05BF), (0x05C1, 0x05C2),
    (0x05C4, 0x05C5), (0x05C7, 0x05C7), (0x0610, 0x061A), (0x064B, 0x065F), (0x0670, 0x0670),
    (0x06D6, 0x06DC), (0x06DF, 0x06E4), (0x06E7, 0x06E8), (0x06EA, 0x06ED), (0x0711, 0x0711),
    (0x0730, 0x074A), (0x07A6, 0x07B0), (0x07EB, 0x07F3), (0x07FD, 0x07FD), (0x0816, 0x0819),
    (0x081B, 0x0823), (0x0825, 0x0827), (0x0829, 0x082D), (0x0859, 0x085B), (0x0897, 0x089F),
    (0x08CA, 0x08E1), (0x08E3, 0x0902), (0x093A, 0x093A), (0x093C, 0x093C), (0x0941, 0x0948),
    (0x094D, 0x094D), (0x0951, 0x0957), (0x0962, 0x0963), (0x0981, 0x0981), (0x09BC, 0x09BC),
    (0x09C1, 0x09C4), (0x09CD, 0x09CD), (0x09E2, 0x09E3), (0x09FE, 0x09FE), (0x0A01, 0x0A02),
    (0x0A3C, 0x0A3C), (0x0A41, 0x0A42), (0x0A47, 0x0A48), (0x0A4B, 0x0A4D), (0x0A51, 0x0A51),
    (0x0A70, 0x0A71), (0x0A75, 0x0A75), (0x0A81, 0x0A82), (0x0ABC, 0x0ABC), (0x0AC1, 0x0AC5),
    (0x0AC7, 0x0AC8), (0x0ACD, 0x0ACD), (0x0AE2, 0x0AE3), (0x0AFA, 0x0AFF), (0x0B01, 0x0B01),
    (0x0B3C, 0x0B3C), (0x0B3F, 0x0B3F), (0x0B41, 0x0B44), (0x0B4D, 0x0B4D), (0x0B55, 0x0B56),
    (0x0B62, 0x0B63), (0x0B82, 0x0B82), (0x0BC0, 0x0BC0), (0x0BCD, 0x0BCD), (0x0C00, 0x0C00),
    (0x0C04, 0x0C04), (0x0C3C, 0x0C3C), (0x0C3E, 0x0C40), (0x0C46, 0x0C48), (0x0C4A, 0x0C4D),
    (0x0C55, 0x0C56), (0x0C62, 0x0C63), (0x0C81, 0x0C81), (0x0CBC, 0x0CBC), (0x0CBF, 0x0CBF),
    (0x0CC6, 0x0CC6), (0x0CCC, 0x0CCD), (0x0CE2, 0x0CE3), (0x0D00, 0x0D01), (0x0D3B, 0x0D3C),
    (0x0D41, 0x0D44), (0x0D4D, 0x0D4D), (0x0D62, 0x0D63), (0x0D81, 0x0D81), (0x0DCA, 0x0DCA),
    (0x0DD2, 0x0DD4), (0x0DD6, 0x0DD6), (0x0E31, 0x0E31), (0x0E34, 0x0E3A), (0x0E47, 0x0E4E),
    (0x0EB1, 0x0EB1), (0x0EB4, 0x0EBC), (0x0EC8, 0x0ECE), (0x0F18, 0x0F19), (0x0F35, 0x0F35),
    (0x0F37, 0x0F37), (0x0F39, 0x0F39), (0x0F71, 0x0F7E), (0x0F80, 0x0F84), (0x0F86, 0x0F87),
    (0x0F8D, 0x0F97), (0x0F99, 0x0FBC), (0x0FC6, 0x0FC6), (0x102D, 0x1030), (0x1032, 0x1037),
    (0x1039, 0x103A), (0x103D, 0x103E), (0x1058, 0x1059), (0x105E, 0x1060), (0x1071, 0x1074),
    (0x1082, 0x1082), (0x1085, 0x1086), (0x108D, 0x108D), (0x109D, 0x109D), (0x135D, 0x135F),
    (0x1712, 0x1714), (0x1732, 0x1733), (0x1752, 0x1753), (0x1772, 0x1773), (0x17B4, 0x17B5),
    (0x17B7, 0x17BD), (0x17C6, 0x17C6), (0x17C9, 0x17D3), (0x17DD, 0x17DD), (0x180B, 0x180D),
    (0x180F, 0x180F), (0x1885, 0x1886), (0x18A9, 0x18A9), (0x1920, 0x1922), (0x1927, 0x1928),
    (0x1932, 0x1932), (0x1939, 0x193B), (0x1A17, 0x1A18), (0x1A1B, 0x1A1B), (0x1A56, 0x1A56),
    (0x1A58, 0x1A5E), (0x1A60, 0x1A60), (0x1A62, 0x1A62), (0x1A65, 0x1A6C), (0x1A73, 0x1A7C),
    (0x1A7F, 0x1A7F), (0x1AB0, 0x1ABD), (0x1ABF, 0x1ACE), (0x1B00, 0x1B03), (0x1B34, 0x1B34),
    (0x1B36, 0x1B3A), (0x1B3C, 0x1B3C), (0x1B42, 0x1B42), (0x1B6B, 0x1B73), (0x1B80, 0x1B81),
    (0x1BA2, 0x1BA5), (0x1BA8, 0x1BA9), (0x1BAB, 0x1BAD), (0x1BE6, 0x1BE6), (0x1BE8, 0x1BE9),
    (0x1BED, 0x1BED), (0x1BEF, 0x1BF1), (0x1C2C, 0x1C33), (0x1C36, 0x1C37), (0x1CD0, 0x1CD2),
    (0x1CD4, 0x1CE0), (0x1CE2, 0x1CE8), (0x1CED, 0x1CED), (0x1CF4, 0x1CF4), (0x1CF8, 0x1CF9),
    (0x1DC0, 0x1DFF), (0x20D0, 0x20DC), (0x20E1, 0x20E1), (0x20E5, 0x20F0), (0x2CEF, 0x2CF1),
    (0x2D7F, 0x2D7F), (0x2DE0, 0x2DFF), (0x302A, 0x302D), (0x3099, 0x309A), (0xA66F, 0xA66F),
    (0xA674, 0xA67D), (0xA69E, 0xA69F), (0xA6F0, 0xA6F1), (0xA802, 0xA802), (0xA806, 0xA806),
    (0xA80B, 0xA80B), (0xA825, 0xA826), (0xA82C, 0xA82C), (0xA8C4, 0xA8C5), (0xA8E0, 0xA8F1),
    (0xA8FF, 0xA8FF), (0xA926, 0xA92D), (0xA947, 0xA951), (0xA980, 0xA982), (0xA9B3, 0xA9B3),
    (0xA9B6, 0xA9B9), (0xA9BC, 0xA9BD), (0xA9E5, 0xA9E5), (0xAA29, 0xAA2E), (0xAA31, 0xAA32),
    (0xAA35, 0xAA36), (0xAA43, 0xAA43), (0xAA4C, 0xAA4C), (0xAA7C, 0xAA7C), (0xAAB0, 0xAAB0),
    (0xAAB2, 0xAAB4), (0xAAB7, 0xAAB8), (0xAABE, 0xAABF), (0xAAC1, 0xAAC1), (0xAAEC, 0xAAED),
    (0xAAF6, 0xAAF6), (0xABE5, 0xABE5), (0xABE8, 0xABE8), (0xABED, 0xABED), (0xFB1E, 0xFB1E),
    (0xFE00, 0xFE0F), (0xFE20, 0xFE2F),
    (0x101FD, 0x101FD), (0x102E0, 0x102E0), (0x10376, 0x1037A), (0x10A01, 0x10A03),
    (0x10A05, 0x10A06), (0x10A0C, 0x10A0F), (0x10A38, 0x10A3A), (0x10A3F, 0x10A3F),
    (0x10AE5, 0x10AE6), (0x10D24, 0x10D27), (0x10D69, 0x10D6D), (0x10EAB, 0x10EAC),
    (0x10EFC, 0x10EFF), (0x10F46, 0x10F50), (0x10F82, 0x10F85), (0x11001, 0x11001),
    (0x11038, 0x11046), (0x11070, 0x11070), (0x11073, 0x11074), (0x1107F, 0x11081),
    (0x110B3, 0x110B6), (0x110B9, 0x110BA), (0x110C2, 0x110C2), (0x11100, 0x11102),
    (0x11127, 0x1112B), (0x1112D, 0x11134), (0x11173, 0x11173), (0x11180, 0x11181),
    (0x111B6, 0x111BE), (0x111C9, 0x111CC), (0x111CF, 0x111CF), (0x1122F, 0x11231),
    (0x11234, 0x11234), (0x11236, 0x11237), (0x1123E, 0x1123E), (0x11241, 0x11241),
    (0x112DF, 0x112DF), (0x112E3, 0x112EA), (0x11300, 0x11301), (0x1133B, 0x1133C),
    (0x11340, 0x11340), (0x11366, 0x1136C), (0x11370, 0x11374), (0x113BB, 0x113C0),
    (0x113CE, 0x113CE), (0x113D0, 0x113D0), (0x113D2, 0x113D2), (0x113E1, 0x113E2),
    (0x11438, 0x1143F), (0x11442, 0x11444), (0x11446, 0x11446), (0x1145E, 0x1145E),
    (0x114B3, 0x114B8), (0x114BA, 0x114BA), (0x114BF, 0x114C0), (0x114C2, 0x114C3),
    (0x115B2, 0x115B5), (0x115BC, 0x115BD), (0x115BF, 0x115C0), (0x115DC, 0x115DD),
    (0x11633, 0x1163A), (0x1163D, 0x1163D), (0x1163F, 0x11640), (0x116AB, 0x116AB),
    (0x116AD, 0x116AD), (0x116B0, 0x116B5), (0x116B7, 0x116B7), (0x1171D, 0x1171D),
    (0x1171F, 0x1171F), (0x11722, 0x11725), (0x11727, 0x1172B), (0x1182F, 0x11837),
    (0x11839, 0x1183A), (0x1193B, 0x1193C), (0x1193E, 0x1193E), (0x11943, 0x11943),
    (0x119D4, 0x119D7), (0x119DA, 0x119DB), (0x119E0, 0x119E0), (0x11A01, 0x11A0A),
    (0x11A33, 0x11A38), (0x11A3B, 0x11A3E), (0x11A47, 0x11A47), (0x11A51, 0x11A56),
    (0x11A59, 0x11A5B), (0x11A8A, 0x11A96), (0x11A98, 0x11A99), (0x11C30, 0x11C36),
    (0x11C38, 0x11C3D), (0x11C3F, 0x11C3F), (0x11C92, 0x11CA7), (0x11CAA, 0x11CB0),
    (0x11CB2, 0x11CB3), (0x11CB5, 0x11CB6), (0x11D31, 0x11D36), (0x11D3A, 0x11D3A),
    (0x11D3C, 0x11D3D), (0x11D3F, 0x11D45), (0x11D47, 0x11D47), (0x11D90, 0x11D91),
    (0x11D95, 0x11D95), (0x11D97, 0x11D97), (0x11EF3, 0x11EF4), (0x11F00, 0x11F01),
    (0x11F36, 0x11F3A), (0x11F40, 0x11F40), (0x11F42, 0x11F42), (0x11F5A, 0x11F5A),
    (0x13440, 0x13440), (0x13447, 0x13455), (0x1611E, 0x16129), (0x1612D, 0x1612F),
    (0x16AF0, 0x16AF4), (0x16B30, 0x16B36), (0x16F4F, 0x16F4F), (0x16F8F, 0x16F92),
    (0x16FE4, 0x16FE4), (0x1BC9D, 0x1BC9E), (0x1CF00, 0x1CF2D), (0x1CF30, 0x1CF46),
    (0x1D167, 0x1D169), (0x1D17B, 0x1D182), (0x1D185, 0x1D18B), (0x1D1AA, 0x1D1AD),
    (0x1D242, 0x1D244), (0x1DA00, 0x1DA36), (0x1DA3B, 0x1DA6C), (0x1DA75, 0x1DA75),
    (0x1DA84, 0x1DA84), (0x1DA9B, 0x1DA9F), (0x1DAA1, 0x1DAAF), (0x1E000, 0x1E006),
    (0x1E008, 0x1E018), (0x1E01B, 0x1E021), (0x1E023, 0x1E024), (0x1E026, 0x1E02A),
    (0x1E08F, 0x1E08F), (0x1E130, 0x1E136), (0x1E2AE, 0x1E2AE), (0x1E2EC, 0x1E2EF),
    (0x1E4EC, 0x1E4EF), (0x1E5EE, 0x1E5EF), (0x1E8D0, 0x1E8D6), (0x1E944, 0x1E94A),
    (0xE0100, 0xE01EF),
];
