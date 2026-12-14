//! What every module starts with (`use crate::prelude::*;`), the way every
//! Kotlin file of the package sees the others: all of the crate's types and
//! functions, the `kt` helpers as `kt::…`, and the collections the port maps
//! Kotlin's onto.

pub use crate::*;

pub use indexmap::{IndexMap, IndexSet};
pub use std::collections::{HashMap, HashSet};
pub use std::sync::{Arc, LazyLock, Mutex};

/// Java's regexes, as far as the core uses them: none needs lookaround or
/// backreferences.
pub use regex::Regex;

/// Terminal column widths, for what the screens measure.
pub use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
