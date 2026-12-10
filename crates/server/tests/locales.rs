//! 訳の file（`crates/server/locales/{en,ja}/main.ftl`）と、コードが引く鍵の突き合わせ（AI-48）。
//! - 日本語と英語は、同じ鍵と、同じ値の名を持つ。
//! - 英語の文に、かなと漢字が無い。
//! - コードが引く鍵は、どちらの言語にも在り、使わない鍵は無い。
//! - 日本語の文は、鍵へ移す前の字と 1 字も違わない（[`JA`] の写し。roster と担当が読む字を、移す時に変えないため）。
#![allow(clippy::disallowed_methods)]

use std::collections::{BTreeMap, BTreeSet};

use pagetray_server::i18n::{Lang, text_in};

/// 訳の file の「鍵 → 文」。注（#）と空の行を除く（文は 1 行に書く決まり）。
fn messages(lang: &str) -> BTreeMap<String, String> {
    let path = format!("{}/locales/{lang}/main.ftl", env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    source
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (key, value) = line
                .split_once(" = ")
                .unwrap_or_else(|| panic!("{path}: 「鍵 = 文」の 1 行でない: {line}"));
            (key.to_owned(), value.to_owned())
        })
        .collect()
}

/// 文の中の値の名（`{ $name }`）。
fn variables(message: &str) -> BTreeSet<String> {
    message
        .split("{ $")
        .skip(1)
        .filter_map(|rest| rest.split_once(" }").map(|(name, _)| name.to_owned()))
        .collect()
}

#[test]
fn 日本語と英語は_同じ鍵と_同じ値の名を持つ() {
    let (en, ja) = (messages("en"), messages("ja"));
    assert_eq!(
        en.keys().collect::<Vec<_>>(),
        ja.keys().collect::<Vec<_>>(),
        "鍵がそろわない"
    );
    for (key, message) in &en {
        assert_eq!(variables(message), variables(&ja[key]), "{key}");
    }
}

#[test]
fn 英語の文に_かなと漢字が無い() {
    for (key, message) in messages("en") {
        let japanese = message.chars().any(|c| {
            matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}' | '\u{3000}'..='\u{303f}')
        });
        assert!(!japanese, "{key}: {message}");
    }
}

/// コードが引く鍵: `text(`・`text_with(`・`text_in(<言語>,` のすぐ後ろに書いた字（鍵は、いつも字でじかに書く決まり）。
/// src の単体の試験の中の鍵も入る。
fn used_keys() -> BTreeSet<String> {
    let dir = format!("{}/src", env!("CARGO_MANIFEST_DIR"));
    let mut keys = BTreeSet::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        for call in ["text(", "text_with(", "text_in("] {
            for rest in source.split(call).skip(1) {
                let rest = rest.trim_start();
                let rest = ["Lang::En,", "Lang::Ja,", "lang,"]
                    .iter()
                    .find_map(|lang| rest.strip_prefix(lang))
                    .unwrap_or(rest)
                    .trim_start();
                // 鍵の形（英小文字・数字・-）の字だけを拾う（この関数の中の字のような、鍵でない物を除く）。
                let key = rest
                    .strip_prefix('"')
                    .and_then(|r| r.split_once('"'))
                    .map(|(key, _)| key)
                    .filter(|key| {
                        !key.is_empty()
                            && key
                                .chars()
                                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                    });
                if let Some(key) = key {
                    keys.insert(key.to_owned());
                }
            }
        }
    }
    keys
}

#[test]
fn コードが引く鍵は_どちらの言語にも在り_使わない鍵は無い() {
    let used = used_keys();
    let known: BTreeSet<String> = messages("en").into_keys().collect();
    let missing: Vec<_> = used.difference(&known).collect();
    assert!(missing.is_empty(), "訳の file に無い鍵: {missing:?}");
    let unused: Vec<_> = known.difference(&used).collect();
    assert!(unused.is_empty(), "コードが引かない鍵: {unused:?}");
}

/// 写しの 1 行: 鍵・見本の値（名と字）・その値を入れた字。
type Copied = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
);

/// 鍵へ移す前（pagetray 2.0.0）の日本語の字の写し: 鍵・見本の値・その値を入れた字。
/// 字を替える時は、ここと CHANGELOG を一緒に直す（roster は、この日本語を担当にそのまま出す）。
const JA: &[Copied] = &[
    (
        "guard-host",
        &[],
        "Host は 127.0.0.1 か localhost だけを受ける",
    ),
    ("guard-origin", &[], "browser の中のページからは書けない"),
    (
        "guard-timeout-seconds",
        &[("n", "5")],
        "時間がかかりすぎた（5 秒）。少し待ってから送り直す",
    ),
    (
        "guard-timeout-ms",
        &[("n", "200")],
        "時間がかかりすぎた（200 ms）。少し待ってから送り直す",
    ),
    (
        "guard-too-large",
        &[("mib", "16")],
        "本文が大きすぎる（16 MiB まで）",
    ),
    ("guard-unreadable-body", &[], "本文が読めない"),
    ("logs-missing", &[], "記録の置き場が無い"),
    ("internal", &[], "pagetray の中で失敗した（記録を見る）"),
    ("busy", &[], "混んでいる。少し待ってから送り直す"),
    // ここから下は、handler の文（AI-48 の段 P2 で鍵へ移した）。castlist に聞けない訳は、訳ごとに 1 文に分けた
    // （移す前は「castlist に聞けない（{訳}）。少し待ってから送り直す」に訳を埋めていた）。
    ("project-reserved", &[], "project に .・..・api は使えない"),
    ("key-dots", &[], "key に . と .. は使えない"),
    ("id-dots", &[], "id に . と .. は使えない"),
    (
        "session-pair",
        &[],
        "sessionIssuer と sessionRef（送り手）は、両方書くか、両方書かない（古い名 actorIssuer と actorRef も同じ）",
    ),
    (
        "session-mismatch",
        &[],
        "sessionIssuer・sessionRef と、古い名 actorIssuer・actorRef の値が違う。sessionIssuer と sessionRef だけを書く",
    ),
    (
        "time-milliseconds",
        &[("name", "sentAt")],
        "sentAt はミリ秒まで",
    ),
    (
        "time-range",
        &[("name", "createdAt")],
        "createdAt は 0001 年から 9999 年までの時刻",
    ),
    // 別の repo の roster が、この日本語の字の頭（「castlist に登録の無い送り手」）で見分けている
    // （roster の cli/src/commands/store.ts の UNREGISTERED。roster は、いつも Accept-Language: ja を付ける）。字を替えない。
    (
        "sender-unregistered",
        &[("ref", "claude.session:a")],
        "castlist に登録の無い送り手（claude.session:a）",
    ),
    (
        "castlist-timeout",
        &[],
        "castlist に聞けない（1 秒で答えが無い）。少し待ってから送り直す",
    ),
    (
        "castlist-unconnected",
        &[],
        "castlist に聞けない（つながらない）。少し待ってから送り直す",
    ),
    (
        "castlist-status",
        &[("status", "500")],
        "castlist に聞けない（castlist が 500 を返した）。少し待ってから送り直す",
    ),
    (
        "castlist-unreadable",
        &[],
        "castlist に聞けない（答えが読めない）。少し待ってから送り直す",
    ),
    (
        "castlist-shape",
        &[],
        "castlist に聞けない（答えの形が合わない）。少し待ってから送り直す",
    ),
    (
        "castlist-missing",
        &[],
        "castlist に聞けない（答えに、聞いた送り手が無い）。少し待ってから送り直す",
    ),
    (
        "token-broken",
        &[],
        "nextToken が読めない（前の答えの nextToken を、そのまま渡す）",
    ),
    (
        "token-other-messages",
        &[],
        "nextToken が読めない（メッセージの検索の nextToken ではない）",
    ),
    (
        "token-other-sort",
        &[],
        "nextToken は、同じ sort の答えの物を渡す",
    ),
    (
        "usage",
        &[],
        "使い方: pagetray-server（image の中では /pagetray-server。環境変数 PAGETRAY_DB・PAGETRAY_LISTEN などで起きる。引数は取らない）",
    ),
];

#[test]
fn 日本語の文は_鍵へ移す前の字と_1_字も違わない() {
    for (key, values, want) in JA {
        let values: Vec<(&'static str, &dyn std::fmt::Display)> = values
            .iter()
            .map(|(name, value)| (*name, value as &dyn std::fmt::Display))
            .collect();
        assert_eq!(text_in(Lang::Ja, key, &values), *want, "{key}");
    }
}

#[test]
fn 写しの表は_訳の_file_の鍵をみな持つ() {
    let table: BTreeSet<String> = JA.iter().map(|(key, _, _)| (*key).to_owned()).collect();
    let known: BTreeSet<String> = messages("ja").into_keys().collect();
    assert_eq!(table, known);
}
