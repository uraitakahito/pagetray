//! 書く命令（backup・api）を、同じ commit の server に向けて打つ。2.x の `page`・`file` の命令は、3.0.0 で外した。

mod common;

use common::{Server, closed_url, run_with};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// メッセージの記録の、要る欄だけの本文。
fn message(text: &str) -> serde_json::Value {
    serde_json::json!({
        "heading": "request",
        "from": "t-1.swe.1",
        "to": "tpm",
        "text": text,
        "sentAt": "2026-11-24T00:00:00Z",
        "state": "waiting",
    })
}

/// API を直に呼んで、Key の違う 2 通を置く（project p。Key は AI-21 と AI-22）。
fn two_messages(s: &Server) {
    for (id, key) in [("m-1", "AI-21"), ("m-2", "AI-22")] {
        let mut body = message(id);
        body["key"] = serde_json::json!(key);
        s.put_message("p", id, &body);
    }
}

/// 試験ごとの、一時の file の path。
fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("pagetray-{}-{name}", std::process::id()))
}

/// `PAGETRAY_NO_DELETE` が付いていれば、`api` の DELETE は置き場に頼まずに止まる（3.0.0 で消す操作は無くなったが、
/// 消す道を呼ばせない決まりとして残す）。読む・置くは止まらない。空と 0 は、付いていない扱い。
#[test]
fn no_delete_in_the_environment_stops_api_deletes() {
    let s = Server::start();
    let env = [("PAGETRAY_NO_DELETE", "1")];
    for args in [
        vec!["api", "-X", "DELETE", "/api/messages", "-f", "project=p"],
        vec![
            "api",
            "--method",
            "delete",
            "/api/messages",
            "-f",
            "project=p",
        ],
    ] {
        let ran = run_with(&s.url, &args, &env, None);
        assert_eq!(ran.code, 1, "{args:?}");
        assert!(ran.stderr.contains("PAGETRAY_NO_DELETE"), "{}", ran.stderr);
        assert_eq!(ran.stdout, "", "{args:?}");
    }
    assert_eq!(
        run_with(&s.url, &["api", "/api/messages"], &env, None).code,
        0
    );
    // 付いていなければ、置き場まで届く（消す操作は無いので、置き場が断る。GET のある道は 405）。
    let ran = run_with(
        &s.url,
        &["api", "-X", "DELETE", "/api/messages"],
        &[("PAGETRAY_NO_DELETE", "0")],
        None,
    );
    assert_eq!(ran.code, 1, "{}", ran.stderr);
    assert!(ran.stderr.contains("405"), "{}", ran.stderr);
    assert!(!ran.stderr.contains("PAGETRAY_NO_DELETE"), "{}", ran.stderr);
}

#[test]
fn api_passes_the_answer_through() {
    let s = Server::start();
    two_messages(&s);
    let ran = s.run(&["api", "/healthz"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let json: serde_json::Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));

    let ran = s.run(&["api", "/api/messages", "-f", "project=p", "-f", "key=AI-21"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let json: serde_json::Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(json["messages"].as_array().unwrap().len(), 1);

    // 断られた答えは、本文を出した上で code 1。stderr に状態の数と誤りの種類。
    let ran = s.run(&["api", "/api/messages", "-f", "maxResults=0"]);
    assert_eq!(ran.code, 1);
    assert!(ran.stdout.contains("\"message\""), "{}", ran.stdout);
    assert!(
        ran.stderr.contains("400 ValidationException"),
        "{}",
        ran.stderr
    );

    // --input があれば POST（-X で替える）。本文の種類は --content-type（既定は application/json）。
    let body = message("api").to_string();
    let ran = run_with(
        &s.url,
        &[
            "api",
            "-X",
            "PUT",
            "/api/projects/p/messages/m-3",
            "--input",
            "-",
        ],
        &[],
        Some(body.as_bytes()),
    );
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let json: serde_json::Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(json["id"], "m-3");
    assert_eq!(json["text"], "api");
    // 違う種類の本文は、置き場が断る。
    let ran = run_with(
        &s.url,
        &[
            "api",
            "-X",
            "PUT",
            "/api/projects/p/messages/m-4",
            "--input",
            "-",
            "--content-type",
            "text/html",
        ],
        &[],
        Some(body.as_bytes()),
    );
    assert_eq!(ran.code, 1, "{}", ran.stderr);
    assert_eq!(s.run(&["api", "api/messages"]).code, 2);
    assert_eq!(s.run(&["api", "/api/messages", "-f", "nope"]).code, 2);
    // 置き場が応えなければ code 3。
    assert_eq!(
        run_with(&closed_url(), &["api", "/healthz"], &[], None).code,
        3
    );
}

/// `temp(name)` で始まる、残った file（書きかけの物を含む）。
fn leftovers(name: &str) -> Vec<std::path::PathBuf> {
    let head = temp(name)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(&head))
        .map(|e| e.path())
        .collect()
}

/// file の mode の下 9 bit。
fn mode(file: &std::path::Path) -> u32 {
    std::fs::metadata(file).unwrap().permissions().mode() & 0o777
}

#[test]
fn backup_writes_a_sqlite_file_and_leaves_no_partial_file() {
    let s = Server::start();
    two_messages(&s);
    let file = temp("backup.db");
    let ran = s.run(&["backup", "-o", file.to_str().unwrap()]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let bytes = std::fs::read(&file).unwrap();
    assert!(bytes.starts_with(b"SQLite format 3\0"));
    assert_eq!(
        ran.stdout,
        format!("写した: {}（{} bytes）\n", file.display(), bytes.len())
    );
    // 写しは作る時から持ち主だけが読める（t-9z75）。
    assert_eq!(mode(&file), 0o600);
    // 前からある 644 の file に書いても、600 の新しい file に替わる。
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let ran = s.run(&["backup", "-o", file.to_str().unwrap()]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!(mode(&file), 0o600);
    std::fs::remove_file(&file).unwrap();

    // 書けない先。
    let ran = s.run(&["backup", "-o", "/nonexistent/dir/backup.db"]);
    assert_eq!(ran.code, 1, "{}", ran.stderr);
    assert!(ran.stderr.contains("写しを書けない"), "{}", ran.stderr);
    // 置き場が応えなければ、file を作らない。
    let ran = run_with(
        &closed_url(),
        &["backup", "-o", file.to_str().unwrap()],
        &[],
        None,
    );
    assert_eq!(ran.code, 3, "{}", ran.stderr);
    assert!(
        leftovers("backup.db").is_empty(),
        "{:?}",
        leftovers("backup.db")
    );
    // -o は要る。
    assert_eq!(s.run(&["backup"]).code, 2);
}

/// 要求を 1 つ受け、答えの頭を返した後、本文を `pieces` に分けて `gap` ずつ空けて送る server。
/// `close` なら送り終えて閉じ、違えば送り終えても閉じずに黙る（途中で止まった置き場のまね）。
fn trickle(head: &'static str, pieces: Vec<Vec<u8>>, gap: Duration, close: bool) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut request = [0; 4096];
        let _ = stream.read(&mut request);
        let _ = stream.write_all(head.as_bytes());
        for piece in pieces {
            std::thread::sleep(gap);
            if stream.write_all(&piece).is_err() {
                return;
            }
        }
        if !close {
            std::thread::sleep(Duration::from_secs(60));
        }
    });
    url
}

/// SQLite の頭の印で始まる、`len` byte の本文。
fn sqlite_body(len: usize) -> Vec<u8> {
    let mut body = b"SQLite format 3\0".to_vec();
    body.resize(len, b'x');
    body
}

#[test]
fn backup_keeps_reading_past_ten_seconds_while_bytes_keep_coming() {
    // 送る間は長くかかってよい。本文が少しずつ届く間は、10 秒を過ぎても切らない。
    let body = sqlite_body(7 * 16);
    let pieces: Vec<Vec<u8>> = body.chunks(16).map(<[u8]>::to_vec).collect();
    let url = trickle(
        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.sqlite3\r\nContent-Length: 112\r\nConnection: close\r\n\r\n",
        pieces,
        Duration::from_secs(2),
        true,
    );
    let file = temp("slow-backup.db");
    let started = Instant::now();
    let ran = run_with(&url, &["backup", "-o", file.to_str().unwrap()], &[], None);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(started.elapsed() > Duration::from_secs(10));
    assert_eq!(std::fs::read(&file).unwrap(), body);
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn backup_that_stops_arriving_is_cut_and_leaves_no_file() {
    // 本文が 10 秒届かなければ、止まった置き場として code 3。書きかけの file は残さない。
    let url = trickle(
        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.sqlite3\r\nContent-Length: 1000\r\n\r\n",
        vec![sqlite_body(100)],
        Duration::from_millis(10),
        false,
    );
    let file = temp("stalled-backup.db");
    let ran = run_with(&url, &["backup", "-o", file.to_str().unwrap()], &[], None);
    assert_eq!(ran.code, 3, "{}", ran.stderr);
    assert!(ran.stderr.contains("10 秒"), "{}", ran.stderr);
    assert!(
        leftovers("stalled-backup.db").is_empty(),
        "{:?}",
        leftovers("stalled-backup.db")
    );
}

#[test]
fn backup_refused_or_not_sqlite_leaves_no_file() {
    let file = temp("refused-backup.db");
    // 置き場が断れば、置き場の訳で code 1。file は作らない。
    let (url, _) = common::canned(
        "HTTP/1.1 503 Service Unavailable\r\nX-Amzn-Errortype: Unavailable\r\nContent-Type: application/json\r\nContent-Length: 20\r\nConnection: close\r\n\r\n{\"message\":\"混む\"}",
    );
    let ran = run_with(&url, &["backup", "-o", file.to_str().unwrap()], &[], None);
    assert_eq!(ran.code, 1, "{}", ran.stderr);
    assert!(ran.stderr.contains("（503 Unavailable）"), "{}", ran.stderr);
    // SQLite の file でない答えは、写しにしない。
    let (url, _) = common::canned(
        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.sqlite3\r\nContent-Length: 28\r\nConnection: close\r\n\r\nSQLite でない字の並び",
    );
    let ran = run_with(&url, &["backup", "-o", file.to_str().unwrap()], &[], None);
    assert_eq!(ran.code, 1, "{}", ran.stderr);
    assert!(
        ran.stderr.contains("SQLite の file でない"),
        "{}",
        ran.stderr
    );
    assert!(
        leftovers("refused-backup.db").is_empty(),
        "{:?}",
        leftovers("refused-backup.db")
    );
}

#[test]
fn api_with_a_content_type_that_cannot_be_a_header_is_a_usage_error() {
    let ran = run_with(
        &closed_url(),
        &[
            "api",
            "/api/messages",
            "--input",
            "-",
            "--content-type",
            "text/html\r\nx: y",
        ],
        &[],
        Some(b"x"),
    );
    assert_eq!(ran.code, 2, "{}", ran.stderr);
    assert!(ran.stderr.contains("--content-type"), "{}", ran.stderr);
}

#[test]
fn api_to_an_unknown_path_is_refused_with_the_body_not_code_4() {
    // api は人が path を書くので、知らない道は打ち間違い。置き場の古さ（code 4）とは言わない。
    let s = Server::start();
    let ran = s.run(&["api", "/api/page"]);
    assert_eq!(ran.code, 1, "{}", ran.stderr);
    assert_eq!(ran.stdout.trim(), "{}");
    assert!(
        ran.stderr.contains("404 UnknownOperationException"),
        "{}",
        ran.stderr
    );
}

#[cfg(unix)]
#[test]
fn backup_stopped_by_a_signal_leaves_no_partial_file() {
    for (signal, code) in [("INT", 130), ("TERM", 143)] {
        // 頭と本文の初めだけを送って黙る置き場。書きかけができてから合図を送る。
        let url = trickle(
            "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.sqlite3\r\nContent-Length: 1000\r\n\r\n",
            vec![sqlite_body(100)],
            Duration::from_millis(10),
            false,
        );
        let name = format!("signal-{signal}-backup.db");
        let file = temp(&name);
        let child = Command::new(common::binary())
            .args(["backup", "-o", file.to_str().unwrap()])
            .env_clear()
            .env("PAGETRAY_URL", &url)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while leftovers(&name).is_empty() {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "書きかけができない"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        // 書きかけに初めの本文が書かれるのを、少し待つ。
        std::thread::sleep(Duration::from_millis(200));
        let sent = Command::new("kill")
            .args([format!("-{signal}"), child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        let out = child.wait_with_output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(code),
            "{signal}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            leftovers(&name).is_empty(),
            "{signal}: {:?}",
            leftovers(&name)
        );
    }
}
