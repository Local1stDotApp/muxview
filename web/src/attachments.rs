//! Files for a message, as the apps add them: each goes to the host's
//! `/tmp` (`xfiles-<token>-<name>`, 0600), and the page puts what names it
//! into the message, where the person sees it before sending. A port of
//! Attachments.kt.

use http::StatusCode;
use muxview_core::{AgentAttachments, AgentError};

use crate::api::{Call, WebError, WebState, denied, handled, io, target};
use crate::header_values::{self, ContentType};
use crate::http::Reply;
use crate::multipart::{self, Cut, Multipart};
use crate::obj;
use crate::setup::refused;

/// Files that go up at once: each is held in memory until all have come.
pub const MAX_ATTACHMENTS: usize = 10;

const MEGABYTE: usize = 1024 * 1024;

const MAX_BYTES: usize = AgentAttachments::MAX_BYTES as usize;

/// The most a part may hold before the reader fails. A file's own limit is
/// checked as it is read, so a file a little over it is read to its end and
/// turned away by name; this one only keeps a field from filling the memory.
const FORM_FIELD_LIMIT: u64 = (MAX_ATTACHMENTS * MAX_BYTES + MEGABYTE) as u64;

/// `POST /api/hosts/{host}/agents/{kind}/attachments`.
pub async fn attachments(state: &WebState, mut call: Call) -> Reply {
    if let Some(answer) = denied(state, &call, true) {
        return answer;
    }
    let (host, home) = match target(state, &call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let files = match Uploads::receive(&mut call).await {
        Ok(files) => files,
        Err(Received::Refused(error)) => return handled(&call, Err(error)),
        Err(Received::Cut(Cut(message))) => {
            eprintln!(
                "muxview-web: a call to {} failed: {message}",
                call.request.uri
            );
            return Reply::cut();
        }
    };
    let answer = async {
        if files.is_empty() {
            return Err(refused(
                StatusCode::BAD_REQUEST,
                "no_files",
                "The upload has no files",
            ));
        }
        // All of them, or none: a file that fails takes the ones before it along.
        let paths = io(move || Ok(host.remote.upload(&files)?)).await?;
        let references: Vec<String> = paths
            .iter()
            .map(|path| AgentAttachments::reference(path, home.kind))
            .collect();
        Ok(Reply::json(
            StatusCode::OK,
            &obj! { "paths" => paths, "references" => references },
        ))
    }
    .await;
    handled(&call, answer)
}

/// Why an upload was not received.
pub enum Received {
    /// Answered as `handled` answers the error.
    Refused(WebError),
    /// The multipart reader failed: no answer at all.
    Cut(Cut),
}

impl From<Cut> for Received {
    fn from(cut: Cut) -> Received {
        Received::Cut(cut)
    }
}

/// The files of an upload, read as Ktor's `receiveMultipart` hands them over.
pub struct Uploads;

impl Uploads {
    /// Each file part's name and bytes, in order. A refused file still lets
    /// the rest of the body be read, so the answer can go.
    pub async fn receive(call: &mut Call) -> Result<Vec<(String, Vec<u8>)>, Received> {
        let other =
            |message: String| Received::Refused(WebError::Agent(AgentError::other(message)));
        let raw = call.header("content-type");
        let content_type = match raw.as_deref() {
            None => ContentType::any(),
            Some(raw) => ContentType::parse(raw).map_err(other)?,
        };
        if !content_type.is("multipart", "form-data") {
            return Err(Received::Refused(refused(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "not_multipart",
                "Send the files as multipart/form-data",
            )));
        }
        // `*/*` never matches, so the header is there.
        let raw = raw.unwrap_or_default();
        // Ktor's reader looks at the header as sent: the last of several
        // types passed above, but the first has to be multipart.
        if !raw
            .get(..10)
            .is_some_and(|start| start.eq_ignore_ascii_case("multipart/"))
        {
            return Err(other(format!(
                "Content type {content_type} is not supported"
            )));
        }
        let boundary = multipart::boundary(&raw).map_err(other)?;
        let Some(body) = call.request.body.take() else {
            return Ok(Vec::new());
        };
        let mut parts = Multipart::new(body, boundary, FORM_FIELD_LIMIT);
        let mut files = Vec::new();
        let mut refusal: Option<WebError> = None;
        while let Some(part) = parts.next_part().await? {
            let Some(sent) = Uploads::file_name(&part).map_err(other)? else {
                // A field, not a file: read whole, then dropped.
                parts.read(0).await?;
                continue;
            };
            // Once one is turned away the rest is read and dropped, so the answer can go.
            if refusal.is_none() && files.len() == MAX_ATTACHMENTS {
                refusal = Some(Uploads::too_many());
            }
            if refusal.is_some() {
                parts.read(0).await?;
                continue;
            }
            let name = Uploads::name(Some(&sent));
            let bytes = parts.read(MAX_BYTES + 1).await?;
            refusal = if bytes.len() > MAX_BYTES {
                Some(refused(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "too_large",
                    &format!("{name} is larger than {} MB", MAX_BYTES / MEGABYTE),
                ))
            } else if bytes.is_empty() {
                Some(refused(
                    StatusCode::BAD_REQUEST,
                    "empty",
                    &format!("{name} is empty"),
                ))
            } else {
                None
            };
            if refusal.is_none() {
                files.push((name, bytes));
            } else {
                files.clear();
            }
        }
        match refusal {
            Some(refusal) => Err(Received::Refused(refusal)),
            None => Ok(files),
        }
    }

    /// The `filename` parameter of the part's `Content-Disposition`, which
    /// makes it a file; `Err` is Ktor's failure on an empty disposition.
    fn file_name(part: &multipart::Part) -> Result<Option<String>, String> {
        let Some(disposition) = part.header("Content-Disposition") else {
            return Ok(None);
        };
        let Some(last) = header_values::parse(disposition).pop() else {
            return Err("List is empty.".to_string());
        };
        Ok(header_values::parameter(&last.params, "filename").map(str::to_string))
    }

    /// The refusal of an eleventh file.
    pub fn too_many() -> WebError {
        refused(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_many",
            &format!("Up to {MAX_ATTACHMENTS} files at a time"),
        )
    }

    /// The file's name as the browser sent it. Browsers send a name's UTF-8
    /// bytes as they are; a name that comes in as one character a byte is
    /// read again as UTF-8, and one that isn't UTF-8 is left as it came.
    pub fn name(sent: Option<&str>) -> String {
        let raw = sent.unwrap_or("").trim();
        let latin = raw.chars().all(|c| u32::from(c) < 0x100);
        let name = if !raw.is_empty() && latin && raw.chars().any(|c| u32::from(c) >= 0x80) {
            let bytes: Vec<u8> = raw.chars().map(|c| u32::from(c) as u8).collect();
            String::from_utf8(bytes).unwrap_or_else(|_| raw.to_string())
        } else {
            raw.to_string()
        };
        if name.is_empty() {
            "paste".to_string()
        } else {
            name
        }
    }
}
