//! 出力の形。`--json` の答えは、字下げした JSON。
//! 2.x の表・tab 区切り・記録の欄の名指し（`page list`・`file list`）は、3.0.0 で `page`・`file` と一緒に外した。

use serde_json::Value;

/// 字下げした JSON の 1 つ（終わりに改行）。
pub fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}
