//! 読む命令（status・completion）と、命令に共通の決まり（応えない置き場・古い置き場・Host・使い方の誤り）を、
//! 同じ commit の新しい server に向けて打つ。2.x の `page`・`file` の命令は、3.0.0 で外した。

mod common;

use common::{Server, canned, closed_url, run_with};

#[test]
fn status_reports_the_server_version() {
    let s = Server::start();
    let ran = s.run(&["status"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let version = env!("CARGO_PKG_VERSION");
    assert!(
        ran.stdout.contains(&format!("サーバーの版: {version}")),
        "{}",
        ran.stdout
    );
    assert!(
        ran.stdout.contains(&format!("pagetray の版: {version}")),
        "{}",
        ran.stdout
    );

    let ran = s.run(&["status", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"url": s.url, "server": version, "cli": version})
    );
}

#[test]
fn a_store_that_is_down_exits_3() {
    let backup = std::env::temp_dir().join(format!("pagetray-{}-down.db", std::process::id()));
    for args in [
        &["status"][..],
        &["api", "/api/messages"],
        &["backup", "-o", backup.to_str().unwrap()],
    ] {
        let ran = run_with(&closed_url(), args, &[], None);
        assert_eq!(ran.code, 3, "{args:?}: {}", ran.stderr);
        assert!(ran.stderr.contains("応えない"), "{}", ran.stderr);
        assert_eq!(ran.stdout, "");
    }
}

#[test]
fn a_store_that_does_not_know_the_operation_exits_4() {
    // 生成した層は、知らない道に 404 UnknownOperationException を返す（定義より古い server）。
    let (url, _) = canned(
        "HTTP/1.1 404 Not Found\r\nX-Amzn-Errortype: UnknownOperationException\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
    );
    let ran = run_with(&url, &["status"], &[], None);
    assert_eq!(ran.code, 4, "{}", ran.stderr);
    assert!(ran.stderr.contains("知らない"), "{}", ran.stderr);
    assert_eq!(ran.stdout, "");
}

#[test]
fn requests_name_127_0_0_1_as_the_host_and_skip_the_proxy() {
    // 置き場は Host が 127.0.0.1・localhost でない要求を断る。つなぐ先の名がどうでも、Host は 127.0.0.1（と --url の port）。
    let (url, heads) = canned(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 33\r\n\r\n{\"status\":\"ok\",\"version\":\"9.9.9\"}",
    );
    // 環境変数の proxy は使わない（使えば、待ち受けの無い proxy につなごうとして code 3 になる）。
    let proxy = closed_url();
    let env = [
        ("HTTP_PROXY", proxy.as_str()),
        ("http_proxy", proxy.as_str()),
        ("ALL_PROXY", proxy.as_str()),
    ];
    let ran = run_with(&url, &["status"], &env, None);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let head = heads.recv().unwrap();
    assert!(head.starts_with("get /healthz http/1.1\r\n"), "{head}");
    let port = url.rsplit(':').next().unwrap();
    assert!(
        head.contains(&format!("\r\nhost: 127.0.0.1:{port}\r\n")),
        "{head}"
    );
    assert!(!head.contains("origin:"), "{head}");
    assert!(ran.stdout.contains("サーバーの版: 9.9.9"), "{}", ran.stdout);
}

#[test]
fn usage_errors_exit_2() {
    let s = Server::start();
    for args in [
        &["nope"][..],
        // 3.0.0 で外した命令。
        &["page", "list"],
        &["file", "list"],
        &["page", "watch"],
        &["status", "--nope"],
        &["backup"],
        &["completion", "nope"],
    ] {
        assert_eq!(s.run(args).code, 2, "{args:?}");
    }
    assert_eq!(
        run_with("https://127.0.0.1:1", &["status"], &[], None).code,
        2
    );
}

#[test]
fn completion_scripts_name_the_command() {
    let s = Server::start();
    for shell in ["bash", "zsh", "fish"] {
        let ran = s.run(&["completion", shell]);
        assert_eq!(ran.code, 0, "{shell}");
        assert!(ran.stdout.contains("pagetray"), "{shell}");
    }
    assert_eq!(
        s.run(&["--version"]).stdout,
        format!("pagetray {}\n", env!("CARGO_PKG_VERSION"))
    );
}

/// 文書（docs/src/cli.md）に、どの命令の名もあるか。命令を足した時に、文書を忘れると落ちる。
#[test]
fn every_command_is_in_the_book() {
    let section = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/src/cli.md"
    ))
    .unwrap();
    let s = Server::start();
    let commands = |args: &[&str]| -> Vec<String> {
        let help = s.run(args).stdout;
        help.lines()
            .skip_while(|line| *line != "Commands:")
            .skip(1)
            .take_while(|line| line.starts_with("  "))
            .filter_map(|line| line.split_whitespace().next().map(str::to_owned))
            .collect()
    };
    let top = commands(&["--help"]);
    assert_eq!(top, ["status", "backup", "api", "completion"], "{top:?}");
    for command in top {
        assert!(
            section.contains(&format!("`pagetray {command}")),
            "docs/src/cli.md に pagetray {command} が無い"
        );
    }
}
