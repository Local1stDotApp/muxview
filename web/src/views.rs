//! What the page is sent: the agent core's types as JSON objects and lists,
//! with the Kotlin server's short field names.

use muxview_core::json::{JsonVal, JsonValObj};

use crate::config::HostConfig;

/// A value that goes into a JSON object as the Kotlin server's maps take
/// it: `None` is `null`.
pub trait IntoJson {
    fn json(self) -> JsonVal;
}

impl IntoJson for JsonVal {
    fn json(self) -> JsonVal {
        self
    }
}

impl IntoJson for JsonValObj {
    fn json(self) -> JsonVal {
        JsonVal::Obj(self)
    }
}

impl IntoJson for Vec<JsonVal> {
    fn json(self) -> JsonVal {
        JsonVal::Arr(self)
    }
}

impl IntoJson for &str {
    fn json(self) -> JsonVal {
        JsonVal::Str(self.to_string())
    }
}

impl IntoJson for String {
    fn json(self) -> JsonVal {
        JsonVal::Str(self)
    }
}

impl IntoJson for &String {
    fn json(self) -> JsonVal {
        JsonVal::Str(self.clone())
    }
}

impl IntoJson for bool {
    fn json(self) -> JsonVal {
        JsonVal::Bool(self)
    }
}

impl IntoJson for i32 {
    fn json(self) -> JsonVal {
        JsonVal::Num(f64::from(self))
    }
}

impl IntoJson for i64 {
    fn json(self) -> JsonVal {
        // Every number the server sends fits a double exactly, as it does
        // in the Kotlin server's JSON.
        JsonVal::Num(self as f64)
    }
}

impl IntoJson for usize {
    fn json(self) -> JsonVal {
        JsonVal::Num(self as f64)
    }
}

impl<T: IntoJson> IntoJson for Option<T> {
    fn json(self) -> JsonVal {
        self.map_or(JsonVal::Null, IntoJson::json)
    }
}

/// A JSON object from `"key" => value` pairs, in order; a key given twice
/// keeps its first place and its last value, as Kotlin's `mapOf` does.
#[macro_export]
macro_rules! obj {
    ($($key:expr => $value:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut map = ::muxview_core::json::JsonValObj::new();
        $( map.insert(::std::string::String::from($key), $crate::views::IntoJson::json($value)); )*
        ::muxview_core::json::JsonVal::Obj(map)
    }};
}

/// A host as the page lists it.
pub fn host(config: &HostConfig) -> JsonVal {
    obj! {
        "id" => &config.id,
        "name" => &config.name,
        "herdr" => config.herdr,
    }
}
