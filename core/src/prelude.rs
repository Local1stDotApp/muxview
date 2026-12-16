//! What every module starts with (`use crate::prelude::*;`): all of the
//! crate's types and functions, the helpers as `text::…`, `time::…` and
//! `ids::…`, and the collections the core uses, ordered and hashed.

pub use crate::*;

pub use indexmap::{IndexMap, IndexSet};
pub use std::collections::{HashMap, HashSet};
pub use std::sync::{Arc, LazyLock, Mutex};

/// Regexes, as far as the core uses them: none needs lookaround,
/// backreferences or a Unicode class. `regex_lite` matches as `regex` does
/// and takes a tenth of its room in the apps, but it reads slowly: a log goes
/// through plain searches first.
pub use regex_lite::{Captures, Regex};

/// Terminal column widths, for what the screens measure.
pub use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
