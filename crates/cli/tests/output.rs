//! 出力の字の言語（AI-48）: stdout・stderr に出す文が、決めた言語で出る。同じ commit の server に向けて打つ。
//! - 英語（`PAGETRAY_LANG=en`）: 置き場の断り・使い方の誤り・status・応えない置き場。
//!   かなと漢字が無い（値として埋まる字を除く）。
//! - 日本語: 行をまたぐ出力（status）の行の並びが、鍵へ移す前と同じ（1 行ごとの字は、src/i18n.rs の写しの表が見る）。
#![allow(clippy::disallowed_methods)]

mod common;

use common::{Ran, Server, canned, closed_url, run_with};

const EN: &[(&str, &str)] = &[("PAGETRAY_LANG", "en")];

fn en(url: &str, args: &[&str]) -> Ran {
    run_with(url, args, EN, None)
}

/// かなと漢字（と、全角の記号）が無い。
#[track_caller]
fn no_japanese(text: &str) {
    let found = text.lines().find(|line| {
        line.chars().any(|c| {
            matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}' | '\u{3000}'..='\u{303f}')
        })
    });
    assert_eq!(found, None);
}

#[test]
fn 英語で_置き場の断りは_置き場の文を英語の枠に入れて出す() {
    // サーバーが英語で返す誤り（CLI は `Accept-Language: en` で頼む）は、英語の枠（何をしようとしたか・状態の数・誤りの種類）に
    // そのまま入る。
    let (url, heads) = canned(
        "HTTP/1.1 503 Service Unavailable\r\nX-Amzn-Errortype: Unavailable\r\nContent-Type: application/json\r\nContent-Length: 22\r\nConnection: close\r\n\r\n{\"message\":\"Busy now\"}",
    );
    let ran = en(&url, &["status"]);
    assert_eq!(ran.code, 1, "{}", ran.stderr);
    assert_eq!(
        ran.stderr,
        "pagetray: The store did not answer that it is alive (503 Unavailable): Busy now\n"
    );
    assert!(
        heads.recv().unwrap().contains("accept-language: en\r\n"),
        "Accept-Language が英語でない"
    );
}

#[test]
fn 英語で_本物の_server_の英語の誤りが_英語の枠に入る() {
    // `api` の命令は、答えの本文をそのまま stdout に出す。崩れた頁の印の断り（400）の文は、サーバーが言語で出し分ける。
    // （前は 16 MiB を超える本文の 413 で見ていたが、サーバーは本文を読む前に断ってつなぎを閉じるので、送っている途中の CLI が
    // 「応えない」になる回が在った。本文を送らない頼みで見る。）
    let s = Server::start();
    let ran = run_with(&s.url, &["api", "/api/messages?nextToken=ff"], EN, None);
    assert_eq!(ran.code, 1, "{}", ran.stderr);
    assert!(
        ran.stdout.contains(
            "Cannot read nextToken (pass the nextToken from the previous answer unchanged)"
        ),
        "{}",
        ran.stdout
    );
    assert_eq!(
        ran.stderr,
        "pagetray: The store returned 400 ValidationException: GET /api/messages?nextToken=ff\n"
    );
    no_japanese(&ran.stdout);
}

#[test]
fn 英語で_使い方の誤り() {
    let s = Server::start();
    for (args, want) in [
        (
            &["api", "api/messages"][..],
            "pagetray: The path must start with / (such as /api/messages): api/messages\n",
        ),
        (
            &["api", "/api/messages", "-f", "nope"],
            "pagetray: Write --field as NAME=VALUE: nope\n",
        ),
    ] {
        let ran = en(&s.url, args);
        assert_eq!((ran.code, ran.stderr.as_str()), (2, want), "{args:?}");
        assert_eq!(ran.stdout, "", "{args:?}");
    }
    let ran = en("ftp://127.0.0.1", &["status"]);
    assert_eq!(
        (ran.code, ran.stderr.as_str()),
        (
            2,
            "pagetray: The store URL must start with http:// (only a store on this Mac is supported): ftp://127.0.0.1\n"
        )
    );
}

#[test]
fn 英語で_status_と_応えない置き場() {
    let s = Server::start();
    let version = env!("CARGO_PKG_VERSION");
    let ran = en(&s.url, &["status"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!(
        ran.stdout,
        format!(
            "Store: {} (alive)\nServer version: {version}\npagetray version: {version}\n",
            s.url
        )
    );

    let url = closed_url();
    let ran = en(&url, &["status"]);
    assert_eq!(ran.code, 3);
    assert!(
        ran.stderr
            .starts_with(&format!("pagetray: The store ({url}) does not respond: ")),
        "{}",
        ran.stderr
    );
    no_japanese(&ran.stderr);
}

#[test]
fn 日本語で_行をまたぐ出力の並びは_鍵へ移す前と同じ() {
    let s = Server::start();
    let version = env!("CARGO_PKG_VERSION");
    let ran = s.run(&["status"]);
    assert_eq!(
        ran.stdout,
        format!(
            "置き場: {}（生きている）\nサーバーの版: {version}\npagetray の版: {version}\n",
            s.url
        )
    );
}
