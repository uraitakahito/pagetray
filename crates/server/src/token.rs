//! 頁の印（nextToken）: 中身の字を改行で繋ぎ、16 進にした物。中は読まずに、前の答えの物をそのまま渡してもらう。
//! 頭の字は検索の種類で、ほかの検索の印と分ける（castlist の server の crates/server/src/token.rs と同じ形）。

use crate::i18n::text;

/// 崩れた印の訳。
pub fn broken() -> String {
    text("token-broken")
}

/// 字を改行で繋ぎ、16 進にする。
pub fn encode(parts: &[&str]) -> String {
    parts
        .join("\n")
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 16 進を戻し、改行で分ける。崩れていれば（空の物も）None。
pub fn decode(token: &str) -> Option<Vec<String>> {
    if token.is_empty()
        || !token.len().is_multiple_of(2)
        || !token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let bytes = (0..token.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&token[i..i + 2], 16))
        .collect::<Result<Vec<u8>, _>>()
        .ok()?;
    let text = String::from_utf8(bytes).ok()?;
    Some(text.split('\n').map(str::to_owned).collect())
}

/// 印を戻し、`kind` の検索の `n` 個の中身（頭の種類を含む）を返す。崩れた物と、種類が同じで数の違う物は崩れた印、
/// 種類の違う物（2.x のページ・file の検索の印など）は、ほかの検索の印の訳。
pub fn read(token: &str, kind: &str, n: usize) -> Result<Vec<String>, String> {
    let parts = decode(token).ok_or_else(broken)?;
    if parts[0] != kind {
        return Err(text("token-other-messages"));
    }
    if parts.len() != n {
        return Err(broken());
    }
    Ok(parts)
}

/// 一覧の次の頁の印: 検索の種類・並べ方の名（`sort`）・前の頁の最後の行の、時刻（残す字）と id。
pub fn next(kind: &str, sort: &str, at: &str, id: i64) -> String {
    encode(&[kind, sort, at, &id.to_string()])
}

/// 一覧の頁の印を読む（前の頁の最後の行の、時刻と id）。崩れた物・ほかの検索の物・sort の違う物は、その訳。
/// ほかの条件は印に結ばない（castlist の ListSessions と同じ）。
pub fn after(token: &str, kind: &str, sort: &str) -> Result<(String, i64), String> {
    let parts = read(token, kind, 4)?;
    let [_, token_sort, at, id] = &parts[..] else {
        return Err(broken());
    };
    if token_sort != sort {
        return Err(text("token-other-sort"));
    }
    let id = id.parse().map_err(|_| broken())?;
    Ok((at.clone(), id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, in_lang};

    const BROKEN: &str = "nextToken が読めない（前の答えの nextToken を、そのまま渡す）";

    #[test]
    fn a_token_reads_back_and_a_broken_or_other_one_is_refused() {
        in_lang(Lang::Ja, || {
            let token = encode(&["messages", "-sentAt", "2026-11-24T00:00:00.000Z", "7"]);
            assert_eq!(
                read(&token, "messages", 4),
                Ok(vec![
                    "messages".to_owned(),
                    "-sentAt".to_owned(),
                    "2026-11-24T00:00:00.000Z".to_owned(),
                    "7".to_owned()
                ])
            );
            // 2.x のページの検索の印。
            assert_eq!(
                read(
                    &encode(&["pages", "-createdAt", "2026-11-24T00:00:00.000Z", "7"]),
                    "messages",
                    4
                ),
                Err("nextToken が読めない（メッセージの検索の nextToken ではない）".to_owned())
            );
            // 種類が同じで、中身の数が違う物は崩れた印。
            for broken in [
                "zz",
                "abc",
                "ff",
                "",
                &encode(&["messages", "x"]),
                &encode(&["messages"]),
            ] {
                assert_eq!(
                    read(broken, "messages", 4),
                    Err(BROKEN.to_owned()),
                    "{broken}"
                );
            }
        });
    }

    #[test]
    fn 言語を決めない所では_英語の文() {
        assert_eq!(
            read("ff", "messages", 4),
            Err(
                "Cannot read nextToken (pass the nextToken from the previous answer unchanged)"
                    .to_owned()
            )
        );
    }
}
