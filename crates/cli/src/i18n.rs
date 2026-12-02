//! CLI が出す字を、訳の file から引く（AI-48。サーバーの crates/server/src/i18n.rs と同じ形）。
//!
//! - 文は、言語ごとの file（`crates/cli/locales/{en,ja}/main.ftl`。Fluent）に置き、コードは鍵で引く。
//!   file は build の時に binary へ埋める（CLI の包みに入るのは binary だけ）。
//! - 言語は、起こす時に 1 度決めて（[`crate::lang::decide`]）、[`choose`] で覚える。CLI は 1 回で終わる process なので、
//!   後から替わらない。決める前に引けば、既定の英語（[`DEFAULT`]）。
//! - 鍵の節は 2 つ:
//!   - help の字（`help-…`・`value-…`・`choice-…`）: 鍵は、命令の木から機械で作る（[`crate::help`]）。コードに鍵の字は書かない。
//!   - 出力の字（stdout・stderr に出す文）: 鍵を字でじかに書いて [`text`]・[`text_with`] で引く
//!     （`out-…`。試験が、コードの中の鍵と訳の file を突き合わせ、日本語の字を、移す前の字の写しと比べる）。
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;

use fluent_templates::fluent_bundle::FluentValue;
use fluent_templates::{LanguageIdentifier, Loader, langid};

use crate::lang::{DEFAULT, Lang};

fluent_templates::static_loader! {
    static LOCALES = {
        locales: "./locales",
        fallback_language: "en",
        // 差し込む値の前後に、向きの見えない印（U+2068・U+2069）を足さない（日本語と英語には要らず、字を比べる側を壊す）。
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

static EN: LanguageIdentifier = langid!("en");
static JA: LanguageIdentifier = langid!("ja");

/// 起こす時に決めた言語。
static CHOSEN: OnceLock<Lang> = OnceLock::new();

fn id(lang: Lang) -> &'static LanguageIdentifier {
    match lang {
        Lang::En => &EN,
        Lang::Ja => &JA,
    }
}

/// この process の言語を決める（起こす時に 1 度だけ。2 度目からは何もしない）。
pub fn choose(lang: Lang) {
    let _ = CHOSEN.set(lang);
}

/// この process の言語。[`choose`] の前は [`DEFAULT`]。
pub fn chosen() -> Lang {
    CHOSEN.get().copied().unwrap_or(DEFAULT)
}

/// 鍵の文を、決めた言語で返す。
pub fn text(key: &str) -> String {
    text_with(key, &[])
}

/// 鍵の文に値を入れて、決めた言語で返す。値は字にして入れる（数も字のまま。言語ごとの桁の区切りを付けない）。
pub fn text_with(key: &str, values: &[(&'static str, &dyn Display)]) -> String {
    text_in(chosen(), key, values)
}

/// 鍵の文に値を入れて、名指した言語で返す。鍵が無ければ、鍵の字（試験が、無い鍵を止める）。
pub fn text_in(lang: Lang, key: &str, values: &[(&'static str, &dyn Display)]) -> String {
    let args: HashMap<Cow<'static, str>, FluentValue<'static>> = values
        .iter()
        .map(|(name, value)| (Cow::Borrowed(*name), FluentValue::from(value.to_string())))
        .collect();
    LOCALES
        .try_lookup_with_args(id(lang), key, &args)
        .unwrap_or_else(|| key.to_owned())
}

/// 鍵が訳の file に在る時だけ、その文を名指した言語で返す（在れば差し替える、の形の鍵のため）。
pub fn find_in(lang: Lang, key: &str) -> Option<String> {
    LOCALES.try_lookup(id(lang), key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 名指した言語で引き_決める前は英語() {
        assert_eq!(text_in(Lang::Ja, "help-status-json", &[]), "JSON で出す");
        assert_eq!(text_in(Lang::En, "help-status-json", &[]), "Print as JSON");
        // 試験の process は言語を決めない。
        assert_eq!(chosen(), Lang::En);
        assert_eq!(text("help-status-json"), "Print as JSON");
    }

    /// 写しの 1 行: 鍵・見本の値（名と字）・その値を入れた字。
    type Copied = (
        &'static str,
        &'static [(&'static str, &'static str)],
        &'static str,
    );

    /// 鍵へ移す前（pagetray 2.0.0）の、出力の日本語の字の写し: 鍵・見本の値・その値を入れた字。
    /// 字は、移す前のコード（client.rs・main.rs）から写した（訳の file からは写さない）。3.0.0 で、`page`・`file` の命令の
    /// 字を外し、`api` の path の例を `/api/messages` に替えた。
    /// 字を替える時は、ここも一緒に直す（roster と担当は、この日本語を読む）。
    /// 改行をまたぐ出力（status）は、行ごとの鍵に分けてある（行の並びは tests/output.rs が見る）。
    const JA_OUTPUT: &[Copied] = &[
        // client.rs
        (
            "out-url-not-http",
            &[("url", "ftp://x")],
            "置き場の URL は http:// で始める（相手は、この Mac の中の置き場だけ）: ftp://x",
        ),
        (
            "out-refused",
            &[
                ("what", "置き場が一覧を返さなかった"),
                ("status", "404"),
                ("kind", "NotFound"),
                ("message", "そのページは無い"),
            ],
            "置き場が一覧を返さなかった（404 NotFound）: そのページは無い",
        ),
        ("out-no-answer-in-time", &[], "10 秒で答えが無い"),
        (
            "out-request-unbuildable",
            &[("error", "E")],
            "要求を組めない: E",
        ),
        (
            "out-request-unbuildable-uri",
            &[("uri", "http://127.0.0.1:8801/x"), ("error", "E")],
            "要求を組めない（http://127.0.0.1:8801/x）: E",
        ),
        (
            "out-not-api-shape",
            &[("url", "http://127.0.0.1:8801"), ("error", "E")],
            "置き場（http://127.0.0.1:8801）の答えが、API の形でない（置き場の URL が違う？）: E",
        ),
        (
            "out-down",
            &[
                ("url", "http://127.0.0.1:8801"),
                ("why", "10 秒で答えが無い"),
            ],
            "置き場（http://127.0.0.1:8801）が応えない: 10 秒で答えが無い",
        ),
        (
            "out-content-type-not-header",
            &[("value", "\"a\\nb\""), ("error", "E")],
            "本文の種類（--content-type）を header にできない（\"a\\nb\"）: E",
        ),
        (
            "out-answer-unreadable-in-time",
            &[],
            "置き場の答えを読めない: 10 秒で読み終えない",
        ),
        (
            "out-answer-unreadable",
            &[("error", "E")],
            "置き場の答えを読めない: E",
        ),
        (
            "out-answer-stalled",
            &[("seconds", "10")],
            "置き場の答えが 10 秒届かない（途中で止まった）",
        ),
        (
            "out-unknown-operation",
            &[("url", "http://127.0.0.1:8801"), ("version", "2.0.0")],
            "置き場（http://127.0.0.1:8801）が、この CLI（pagetray 2.0.0）の呼ぶ操作を知らない（置き場の版が古い）。置き場を上げて、版を合わせる",
        ),
        // main.rs
        ("out-cannot-start", &[("error", "E")], "動かせない: E"),
        (
            "out-cannot-write-output",
            &[("error", "E")],
            "出力を書けない: E",
        ),
        (
            "out-status-refused",
            &[],
            "置き場が生きていると答えなかった",
        ),
        (
            "out-status-store",
            &[("url", "http://127.0.0.1:8801"), ("state", "生きている")],
            "置き場: http://127.0.0.1:8801（生きている）",
        ),
        ("out-status-alive", &[], "生きている"),
        (
            "out-status-server-version",
            &[("version", "2.0.0")],
            "サーバーの版: 2.0.0",
        ),
        (
            "out-status-cli-version",
            &[("version", "2.0.0")],
            "pagetray の版: 2.0.0",
        ),
        (
            "out-backup-refused",
            &[],
            "置き場が DB の写しを返さなかった",
        ),
        (
            "out-backup-cannot-write",
            &[("file", "a.db"), ("error", "E")],
            "写しを書けない（a.db）: E",
        ),
        ("out-backup-not-sqlite", &[], "SQLite の file でない"),
        (
            "out-backup-stopped",
            &[("signal", "SIGINT"), ("file", "a.db")],
            "合図（SIGINT）で止めた。書きかけの写しは消した（a.db）",
        ),
        (
            "out-backup-done",
            &[("file", "a.db"), ("size", "1234567")],
            "写した: a.db（1234567 bytes）",
        ),
        (
            "out-signal-unavailable",
            &[("error", "E")],
            "止める合図を受けられない: E",
        ),
        (
            "out-api-path",
            &[("path", "api/messages")],
            "path は / で始める（/api/messages など）: api/messages",
        ),
        (
            "out-stdin-unreadable",
            &[("error", "E")],
            "stdin を読めない: E",
        ),
        (
            "out-file-unreadable",
            &[("file", "a.html"), ("error", "E")],
            "file を読めない（a.html）: E",
        ),
        (
            "out-api-field",
            &[("field", "x")],
            "--field は 名=値 の形で書く: x",
        ),
        (
            "out-api-refused",
            &[
                ("status", "404"),
                ("kind", "NotFound"),
                ("method", "GET"),
                ("path", "/api/x"),
            ],
            "置き場が 404 NotFound を返した: GET /api/x",
        ),
        (
            "out-no-delete",
            &[],
            "PAGETRAY_NO_DELETE が付いているので、消さない（何も消していない）",
        ),
    ];

    #[test]
    fn 出力の日本語の文は_鍵へ移す前の字と_1_字も違わない() {
        for (key, values, want) in JA_OUTPUT {
            let values: Vec<(&'static str, &dyn Display)> = values
                .iter()
                .map(|(name, value)| (*name, value as &dyn Display))
                .collect();
            assert_eq!(text_in(Lang::Ja, key, &values), *want, "{key}");
        }
    }

    #[test]
    fn 写しの表は_訳の_file_の出力の鍵をみな持つ() {
        use std::collections::BTreeSet;
        let table: BTreeSet<&str> = JA_OUTPUT.iter().map(|(key, _, _)| *key).collect();
        assert_eq!(table.len(), JA_OUTPUT.len(), "表に同じ鍵が 2 度ある");
        let known: BTreeSet<&str> = include_str!("../locales/ja/main.ftl")
            .lines()
            .filter_map(|line| line.split_once(" = "))
            .map(|(key, _)| key)
            .filter(|key| key.starts_with("out-"))
            .collect();
        assert_eq!(table, known);
    }

    #[test]
    fn 英語の出力の文は_値を入れても_かなと漢字が無い() {
        // 値は英数字に替えて入れる（値として埋める字は、言語を問わない）。
        for (key, values, _) in JA_OUTPUT {
            // 値ごとに違う見本を入れる（英語の文が、値を 1 つ落としていても見つけるため）。
            let samples: Vec<String> = (0..values.len()).map(|i| format!("x7v{i}z")).collect();
            let values: Vec<(&'static str, &dyn Display)> = values
                .iter()
                .zip(&samples)
                .map(|((name, _), sample)| (*name, sample as &dyn Display))
                .collect();
            let text = text_in(Lang::En, key, &values);
            assert_ne!(text, *key, "英語に無い鍵");
            let japanese = text.chars().any(|c| {
                matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}' | '\u{3000}'..='\u{303f}')
            });
            assert!(!japanese, "{key}: {text}");
            for ((name, _), sample) in values.iter().zip(&samples) {
                assert!(
                    text.contains(sample.as_str()),
                    "{key}: 値 {name} が入らない: {text}"
                );
            }
        }
    }

    #[test]
    fn 無い鍵は_鍵の字を返す() {
        assert_eq!(text_in(Lang::Ja, "no-such-key", &[]), "no-such-key");
        assert_eq!(find_in(Lang::Ja, "no-such-key"), None);
        assert_eq!(find_in(Lang::Ja, "value-fields").as_deref(), Some("名=値"));
    }
}
