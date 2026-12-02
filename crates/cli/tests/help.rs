//! help の言語（AI-48）: `--help` と補完の script の字が、決めた言語（`--lang` → `PAGETRAY_LANG` → `LC_ALL` → `LC_MESSAGES` →
//! `LANG` → 英語）で出る。
//! - 日本語の help は、写し（tests/fixtures/help/ja/<命令>.txt）と 1 字も違わない。写しは、字を訳の file へ移す前の binary の
//!   出力に、`--lang` の行（この時に足した引数）だけを足した物。help の字を替える時は、写しも一緒に直す。
//! - 英語の help に、かなと漢字が無い。
//!
//! どの試験も置き場には届かない（`--help` と使い方の誤りと `completion` は、置き場を呼ぶ前に終わる）。
#![allow(clippy::disallowed_methods)]

mod common;

use common::{Ran, canned, run_with};

/// 置き場の URL。help の `--url` の行に出る（`[env: PAGETRAY_URL=…]`）ので、写しと同じ字に決める。
const URL: &str = "http://127.0.0.1:8806";

/// help を持つ命令（`help` の subcommand は切ってあるので、どれも `pagetray <命令> --help` で出す）。
const COMMANDS: &[&[&str]] = &[&[], &["status"], &["backup"], &["api"], &["completion"]];

const JA: (&str, &str) = ("PAGETRAY_LANG", "ja");
const EN: (&str, &str) = ("PAGETRAY_LANG", "en");

/// `pagetray <args>` を、言語の環境 `env` で打つ。
fn run(args: &[&str], env: &[(&str, &str)]) -> Ran {
    run_with(URL, args, env, None)
}

/// `pagetray <before> <command> --help` の出力。
fn help(before: &[&str], command: &[&str], env: &[(&str, &str)]) -> String {
    let args: Vec<&str> = before
        .iter()
        .chain(command)
        .chain(&["--help"])
        .copied()
        .collect();
    let ran = run(&args, env);
    assert_eq!(ran.code, 0, "{args:?}: {}", ran.stderr);
    assert_eq!(ran.stderr, "", "{args:?}");
    ran.stdout
}

fn japanese(text: &str) -> Option<&str> {
    text.lines().find(|line| {
        line.chars().any(|c| {
            matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}' | '\u{3000}'..='\u{303f}')
        })
    })
}

/// 写しの file の名（`backup` は `backup.txt`。いちばん上は `pagetray.txt`）。
fn fixture(command: &[&str]) -> String {
    let name = if command.is_empty() {
        "pagetray".to_owned()
    } else {
        command.join("-")
    };
    let path = format!(
        "{}/tests/fixtures/help/ja/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn 日本語の_help_は_写しと_1_字も違わない() {
    for command in COMMANDS {
        assert_eq!(help(&[], command, &[JA]), fixture(command), "{command:?}");
    }
}

#[test]
fn 英語の_help_に_かなと漢字が無い() {
    for command in COMMANDS {
        // 環境で決めた英語と、引数で決めた英語（環境は日本語）。
        for (before, env) in [(&[][..], EN), (&["--lang", "en"][..], JA)] {
            let out = help(before, command, &[env]);
            assert_eq!(japanese(&out), None, "{before:?} {command:?}");
            // 説明の鍵が無いと、頭の行（命令の説明）が消える。
            assert!(!out.starts_with("Usage:"), "{before:?} {command:?}: {out}");
        }
    }
}

#[test]
fn 言語の環境が無ければ_help_は英語() {
    // run_with は PAGETRAY_LANG=ja を付けるので、空で上書きする（空の値は、無い物として次を見る）。
    let out = help(&[], &[], &[("PAGETRAY_LANG", "")]);
    assert!(
        out.starts_with("Operate the store of AI-to-AI message records (pagetray)\n"),
        "{out}"
    );
    let out = help(&[], &[], &[("PAGETRAY_LANG", ""), ("LANG", "ja_JP.UTF-8")]);
    assert!(
        out.starts_with("AI 同士のメッセージの記録の置き場（pagetray）を操作する\n"),
        "{out}"
    );
}

#[test]
fn 引数の_lang_は_環境より先() {
    let out = help(&["--lang", "en"], &[], &[JA]);
    assert!(
        out.starts_with("Operate the store of AI-to-AI message records (pagetray)\n"),
        "{out}"
    );
    let out = help(&["--lang=ja"], &[], &[EN]);
    assert!(
        out.starts_with("AI 同士のメッセージの記録の置き場（pagetray）を操作する\n"),
        "{out}"
    );
    // 命令の後ろに書いてもよい。
    let out = help(&["backup", "--lang", "en"], &[], &[JA]);
    assert!(
        out.starts_with("Take a copy of the DB (a single SQLite file)\n"),
        "{out}"
    );
    let out = help(&["backup", "--lang=en"], &[], &[JA]);
    assert!(out.contains("--output <FILE>"), "{out}");
}

#[test]
fn lang_でない所の_lang_は読まない() {
    // `--` の後ろは、位置の引数の値（api の path）。
    let ran = run(&["api", "--help", "--", "--lang", "en"], &[JA]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!(ran.stdout, fixture(&["api"]));
    // 値を取る引数の値（`-` で始まってよい query の引数）。
    let ran = run(&["api", "-f", "--lang=en", "--help"], &[JA]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!(ran.stdout, fixture(&["api"]));
}

#[test]
fn lang_に_ja_と_en_のほかの値は_使い方の誤り() {
    for args in [
        &["--lang", "fr", "status"][..],
        &["status", "--lang=ja_JP"],
        &["--lang", "fr", "--help"],
    ] {
        let ran = run(args, &[JA]);
        assert_eq!(ran.code, 2, "{args:?}: {}", ran.stderr);
        assert_eq!(ran.stdout, "", "{args:?}");
        assert!(ran.stderr.contains("--lang <LANG>"), "{}", ran.stderr);
        assert!(
            ran.stderr.contains("[possible values: ja, en]"),
            "{}",
            ran.stderr
        );
    }
    // 値が無い。
    let ran = run(&["status", "--lang"], &[JA]);
    assert_eq!(ran.code, 2, "{}", ran.stderr);
}

#[test]
fn 引数の_lang_は_サーバーへの頼みの言語にもなる() {
    for (args, want) in [
        (&["--lang", "en", "status"][..], "accept-language: en\r\n"),
        (&["status", "--lang=ja"], "accept-language: ja\r\n"),
        (&["status"], "accept-language: ja\r\n"),
    ] {
        let (url, heads) = canned(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 33\r\n\r\n{\"status\":\"ok\",\"version\":\"9.9.9\"}",
        );
        let ran = run_with(&url, args, &[JA], None);
        assert_eq!(ran.code, 0, "{args:?}: {}", ran.stderr);
        let head = heads.recv().unwrap();
        assert!(head.contains(want), "{args:?}: {head}");
    }
}

#[test]
fn 補完の_script_に_決めた言語の_help_の字が入る() {
    // 命令の説明・引数の説明。
    let ran = run(&["completion", "zsh"], &[JA]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    for text in [
        "DB の写し（SQLite の file 1 つ）を取る",
        "置き場が生きているかと、サーバーの版を見る",
    ] {
        assert!(ran.stdout.contains(text), "{text}");
    }

    let ran = run(&["--lang", "en", "completion", "zsh"], &[JA]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    for text in [
        "Take a copy of the DB (a single SQLite file)",
        "Check that the store is alive and show the server version",
    ] {
        assert!(ran.stdout.contains(text), "{text}");
    }
    assert_eq!(japanese(&ran.stdout), None);

    let ran = run(&["completion", "fish"], &[EN]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(
        ran.stdout
            .contains("Take a copy of the DB (a single SQLite file)"),
        "{}",
        ran.stdout
    );
    assert_eq!(japanese(&ran.stdout), None);
}
