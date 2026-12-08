//! The page's files, built into the binary and served as the Kotlin server's
//! `staticResources("/", "static") { default("index.html") }` serves them:
//! a path names a file, else the folder's `index.html`, else the page's
//! `index.html`, so the page's own routes load the page.

use std::borrow::Cow;

use rust_embed::RustEmbed;

/// `web/ui/dist`, as `npm run build` leaves it. Without it the server still
/// builds and says how to build the page.
#[derive(RustEmbed)]
#[folder = "ui/dist/"]
#[allow_missing = true]
struct Page;

/// What the server says at `/` when the page was not built into it.
pub const NOT_BUILT: &str = "Muxview's page is not built. Run `npm ci && npm run build` in web/ui, then build the server again.";

/// Ktor's resource folder: every path is looked up below it.
const PACKAGE: &str = "static";

/// The page's default file.
const INDEX: &str = "index.html";

/// How long a browser may keep a built file under `assets/`: its name holds
/// a hash of its content, so a new build gives it a new name and the old
/// one never changes.
pub const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// `index.html` names the current build's files, so the browser asks again
/// each time whether it changed.
pub const REVALIDATE: &str = "no-cache";

/// A file of the page, with the content type Ktor gives it.
pub struct File {
    pub bytes: Cow<'static, [u8]>,
    pub content_type: &'static str,
    pub cache_control: Option<&'static str>,
}

/// Whether the page was built into this binary.
pub fn built() -> bool {
    Page::get(INDEX).is_some()
}

/// The file for `relative`, the path's segments joined with `/`: Err with
/// Ktor's message for a path that climbs out with `..`, a 400.
pub fn resolve(relative: &str) -> Result<Option<File>, String> {
    let normalized = normalised_path(relative)?;
    if let Some(path) = &normalized
        && let Some(file) = file(path)
    {
        return Ok(Some(file));
    }
    let index = match normalized {
        Some(path) => Some(format!("{path}/{INDEX}")),
        None => normalised_path(&format!("{relative}/{INDEX}"))?,
    };
    if let Some(file) = index.as_deref().and_then(file) {
        return Ok(Some(file));
    }
    Ok(file(&format!("{PACKAGE}/{INDEX}")))
}

/// The embedded file at a resource path (`static/…`); folders are not files.
fn file(resource: &str) -> Option<File> {
    let key = resource.strip_prefix(PACKAGE)?.strip_prefix('/')?;
    let embedded = Page::get(key)?;
    Some(File {
        bytes: embedded.data,
        content_type: content_type(resource),
        cache_control: cache_control(key),
    })
}

/// The `Cache-Control` the page's file at `path` (below the page's folder)
/// goes with; other files go without one, as from the Kotlin server.
pub fn cache_control(path: &str) -> Option<&'static str> {
    if path == INDEX || path.ends_with("/index.html") {
        Some(REVALIDATE)
    } else if path.starts_with("assets/") {
        Some(IMMUTABLE)
    } else {
        None
    }
}

/// Ktor's `normalisedPath("static", path)`: None for a path that ends in a
/// slash, Err for one with a `..` component, else the resource path with
/// the components Ktor drops or cleans.
fn normalised_path(path: &str) -> Result<Option<String>, String> {
    if path.ends_with('/') || path.ends_with('\\') {
        return Ok(None);
    }
    let components: Vec<&str> = path.split(['/', '\\']).collect();
    if components.contains(&"..") {
        return Err(format!(
            "Relative path should not contain path traversing characters: {path}"
        ));
    }
    let mut kept: Vec<String> = Vec::new();
    for component in std::iter::once(PACKAGE).chain(components) {
        if !should_be_replaced(component) {
            kept.push(component.to_string());
            continue;
        }
        if component.is_empty()
            || component == "."
            || component == "~"
            || RESERVED_WORDS.contains(&component.to_ascii_uppercase().as_str())
        {
            continue;
        }
        if component == ".." {
            kept.pop();
            continue;
        }
        let filtered: String = component
            .chars()
            .filter(|&c| c >= ' ' && !RESERVED_CHARACTERS.contains(&c))
            .collect();
        let trimmed = filtered.trim_end_matches([' ', '.']);
        if !trimmed.is_empty() {
            kept.push(trimmed.to_string());
        }
    }
    Ok(Some(kept.join("/")))
}

/// Names Windows keeps for devices, which Ktor drops from a path.
const RESERVED_WORDS: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Characters Ktor takes out of a path component.
const RESERVED_CHARACTERS: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// Ktor's `shouldBeReplaced`: a component its normalisation changes.
fn should_be_replaced(component: &str) -> bool {
    if component.is_empty() || component == "." || component == ".." || component == "~" {
        return true;
    }
    if RESERVED_WORDS.contains(&component.to_ascii_uppercase().as_str()) {
        return true;
    }
    if component.ends_with([' ', '.']) {
        return true;
    }
    component
        .chars()
        .any(|c| c < ' ' || RESERVED_CHARACTERS.contains(&c))
}

/// The content type Ktor's `defaultForFileExtension` gives the file at
/// `path`: its extension runs from the first dot of its name.
pub fn content_type(path: &str) -> &'static str {
    let name_at = path.rfind('/').or_else(|| path.rfind('\\')).unwrap_or(0);
    let extension = path[name_at..]
        .find('.')
        .map_or("", |dot| &path[name_at + dot + 1..]);
    for_extension(extension)
}

/// Ktor's lookup for an extension such as "js" or "min.js": without case,
/// dropping a leading part at a time until one is known.
pub fn for_extension(extension: &str) -> &'static str {
    let mut current = extension
        .strip_prefix('.')
        .unwrap_or(extension)
        .to_ascii_lowercase();
    while !current.is_empty() {
        if let Some(found) = known_type(&current) {
            return found;
        }
        current = current
            .split_once('.')
            .map_or(String::new(), |(_, rest)| rest.to_string());
    }
    "application/octet-stream"
}

/// The types Ktor gives the kinds of files a web page is built from, with
/// the charset it adds to text. Ktor's own table knows many more; the page
/// ships only HTML, JavaScript, CSS and JSON.
fn known_type(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "html" | "htm" => "text/html; charset=UTF-8",
        "css" => "text/css; charset=UTF-8",
        "js" | "mjs" => "text/javascript; charset=UTF-8",
        "json" => "application/json",
        "map" => "application/x-navimap",
        "svg" => "image/svg+xml; charset=UTF-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "eot" => "application/vnd.ms-fontobject",
        "txt" => "text/plain; charset=UTF-8",
        "xml" => "application/xml; charset=UTF-8",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "csv" => "text/csv; charset=UTF-8",
        "md" => "text/markdown; charset=UTF-8",
        "yaml" => "application/yaml",
        "bin" => "application/macbinary",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_normalise_as_ktor_normalises_them() {
        assert_eq!(normalised_path("app.js"), Ok(Some("static/app.js".into())));
        assert_eq!(normalised_path(""), Ok(Some("static".into())));
        assert_eq!(normalised_path("l10n/"), Ok(None));
        assert_eq!(normalised_path("a\\"), Ok(None));
        assert_eq!(
            normalised_path("./x/~/CON/nul.txt/b. /c"),
            Ok(Some("static/x/nul.txt/b/c".into()))
        );
        assert_eq!(
            normalised_path("a:b*c\u{1}d"),
            Ok(Some("static/abcd".into()))
        );
        assert_eq!(
            normalised_path("a/../b"),
            Err("Relative path should not contain path traversing characters: a/../b".into())
        );
        assert_eq!(
            normalised_path("..\\x"),
            Err("Relative path should not contain path traversing characters: ..\\x".into())
        );
        assert_eq!(normalised_path("..."), Ok(Some("static".into())));
    }

    #[test]
    fn extensions_run_from_the_first_dot_of_the_name() {
        assert_eq!(
            content_type("static/app.js"),
            "text/javascript; charset=UTF-8"
        );
        assert_eq!(
            content_type("static/x.min.JS"),
            "text/javascript; charset=UTF-8"
        );
        assert_eq!(content_type("static/a.b/c"), "application/octet-stream");
        assert_eq!(content_type("static/l10n/en.json"), "application/json");
        assert_eq!(content_type("static/README"), "application/octet-stream");
    }

    /// The names a bundler gives the page's built files, one folder down.
    #[test]
    fn built_files_one_folder_down_keep_their_types() {
        let types = [
            (
                "static/assets/index-DiwrgTda.js",
                "text/javascript; charset=UTF-8",
            ),
            (
                "static/assets/index-B7mGk1Qz.css",
                "text/css; charset=UTF-8",
            ),
            (
                "static/assets/react-dom.production-x1Y2.js",
                "text/javascript; charset=UTF-8",
            ),
            (
                "static/assets/logo-Cw3s9.svg",
                "image/svg+xml; charset=UTF-8",
            ),
            (
                "static/assets/inter-latin-400-normal-Bq7c.woff2",
                "font/woff2",
            ),
            ("static/assets/icon-512-Ab12.png", "image/png"),
            (
                "static/assets/manifest-9f.webmanifest",
                "application/manifest+json",
            ),
            ("static/l10n/en.json", "application/json"),
        ];
        for (path, expected) in types {
            assert_eq!(content_type(path), expected, "{path}");
        }
    }

    #[test]
    fn only_hashed_files_are_kept_and_the_index_is_asked_for_again() {
        assert_eq!(cache_control("assets/index-DiwrgTda.js"), Some(IMMUTABLE));
        assert_eq!(
            cache_control("assets/fonts/inter-Bq7c.woff2"),
            Some(IMMUTABLE)
        );
        assert_eq!(cache_control("index.html"), Some(REVALIDATE));
        assert_eq!(cache_control("help/index.html"), Some(REVALIDATE));
        assert_eq!(cache_control("app.js"), None);
        assert_eq!(cache_control("l10n/en.json"), None);
        assert_eq!(cache_control("assets"), None);
    }
}
