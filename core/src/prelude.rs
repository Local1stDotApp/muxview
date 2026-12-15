//! What every module starts with (`use crate::prelude::*;`): all of the
//! crate's types and functions, the helpers as `text::…`, `time::…` and
//! `ids::…`, and the collections the core uses, ordered and hashed.

pub use crate::*;

pub use indexmap::{IndexMap, IndexSet};
pub use std::collections::{HashMap, HashSet};
pub use std::sync::{Arc, LazyLock, Mutex};

/// Regexes, as far as the core uses them: none needs lookaround or
/// backreferences.
pub use regex::Regex;

/// Terminal column widths, for what the screens measure.
pub use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
