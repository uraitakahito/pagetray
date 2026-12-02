//! CLI の試験の土台。同じ commit の server（pagetray-server の app）を、試験ごとに一時の DB と空いている port で
//! 起こし、build した `pagetray` をそこに向けて打つ。試験の材料は、同じ Router に直に要求を通して置く。
#![allow(dead_code)]

use axum::Router;
use axum::body::Body;
use axum::http::{Request, header};
use http_body_util::BodyExt;
use pagetray_server::db::Db;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use tower::ServiceExt;

pub struct Server {
    pub url: String,
    app: Router,
    runtime: tokio::runtime::Runtime,
    dir: PathBuf,
}

impl Server {
    pub fn start() -> Self {
        static SEQ: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pagetray-test-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let path = dir.join("pages.db");
        let (app, listener) = runtime.block_on(async {
            let db = Arc::new(Db::open(&path).await.unwrap());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            (pagetray_server::app(db), listener)
        });
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        // 試験の間、待ち受け続ける（runtime を落とすと止まる）。
        let serve = axum::serve(listener, app.clone());
        runtime.spawn(async move { serve.await });
        Self {
            url,
            app,
            runtime,
            dir,
        }
    }

    /// `pagetray` を、この server に向けて打つ。
    pub fn run(&self, args: &[&str]) -> Ran {
        run_with(&self.url, args, &[], None)
    }

    /// Router に要求を 1 つ通し、状態の数と、答えの本文（JSON に読めなければ Null）を返す。
    pub fn send(
        &self,
        method: &str,
        uri: &str,
        content_type: Option<&str>,
        body: Vec<u8>,
    ) -> (u16, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "127.0.0.1");
        if let Some(t) = content_type {
            request = request.header(header::CONTENT_TYPE, t);
        }
        let request = request.body(Body::from(body)).unwrap();
        self.runtime.block_on(async {
            let response = self.app.clone().oneshot(request).await.unwrap();
            let status = response.status().as_u16();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        })
    }

    /// メッセージの記録を、API を直に呼んで置く・書き足す（CLI に、その命令は無い）。
    pub fn put_message(&self, project: &str, id: &str, body: &serde_json::Value) {
        let uri = format!("/api/projects/{project}/messages/{id}");
        let (status, json) = self.send(
            "PUT",
            &uri,
            Some("application/json"),
            body.to_string().into_bytes(),
        );
        assert!(status == 201 || status == 200, "{status}: {json}");
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// 命令の結果。
pub struct Ran {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// 打つ binary。ふだんは、この試験と一緒に build した物。`$PAGETRAY_TEST_BIN` があれば、その file
/// （CI の job `cli` と release が、外に出すその binary を試すのに使う）。
pub fn binary() -> String {
    std::env::var("PAGETRAY_TEST_BIN").unwrap_or_else(|_| env!("CARGO_BIN_EXE_pagetray").to_owned())
}

/// `pagetray` を打つ。環境変数は受け継がず（手元の `PAGETRAY_*` や proxy に左右されないように）、名指した物だけを渡す。
pub fn run_with(url: &str, args: &[&str], env: &[(&str, &str)], stdin: Option<&[u8]>) -> Ran {
    let mut child = Command::new(binary())
        .args(args)
        .env_clear()
        .env("PAGETRAY_URL", url)
        // 言語は日本語に決める（言語の環境が無いと、CLI は英語で出し、サーバーにも英語を頼む。AI-48）。
        // 試験は日本語の字を見る。ほかの言語を見る試験は、env で上書きする。
        .env("PAGETRAY_LANG", "ja")
        .envs(env.iter().copied())
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = stdin {
        child.stdin.take().unwrap().write_all(input).unwrap();
    }
    let Output {
        status,
        stdout,
        stderr,
    } = child.wait_with_output().unwrap();
    Ran {
        code: status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    }
}

/// だれも待ち受けていない所（`127.0.0.1:1`）。
///
/// 空いた口を取って放した所にすると、並んで走る別の試験の偽の server が同じ口を取ることがあり、頼みがそこに届いて
/// 試験が揺れた（AI-56。Linux では手放した口がまた渡る）。番号 1 は、OS が `127.0.0.1:0` で渡す帯（既定で Linux は
/// 32768〜、macOS は 49152〜）の外なので、並ぶ試験の偽の server が取ることは無い。待ち受ける物が居れば、揺れでなく、
/// ここで落ちる。
pub const NOWHERE: &str = "127.0.0.1:1";

/// だれも待ち受けていない URL（つなぐと、すぐ断られる）。
pub fn closed_url() -> String {
    assert_refused(NOWHERE);
    format!("http://{NOWHERE}")
}

/// `addr` へつなぎ、すぐ断られる（ECONNREFUSED）ことを確かめる。つながった・待たされた時は、訳を書いて落ちる。
pub fn assert_refused(addr: &str) {
    let to = addr.parse().unwrap();
    match std::net::TcpStream::connect_timeout(&to, std::time::Duration::from_secs(2)) {
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {}
        Ok(_) => panic!(
            "{addr} で何かが待ち受けている。だれも待ち受けていない所の試験は、この機械では流せない"
        ),
        Err(e) => panic!(
            "{addr} へつなぐと、断られずに {e} になった。だれも待ち受けていない所の試験は、この機械では流せない"
        ),
    }
}

/// どの要求にも、決まった答えを 1 つ返すだけの server。受けた要求の頭（要求の行と header。小文字にした物）を、
/// 受けた順に channel に送る。
pub fn canned(response: &'static str) -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let (heads, received) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut head = String::new();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                head.push_str(&line.to_ascii_lowercase());
            }
            // 本文があれば読み捨てる。
            if let Some(length) = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|n| n.trim().parse::<u64>().ok())
            {
                let _ = std::io::copy(&mut reader.by_ref().take(length), &mut std::io::sink());
            }
            let _ = heads.send(head);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (url, received)
}

/// 要求を受けた順に、`answers` の答えを 1 つずつ返す server（`answers` を使い切れば閉じる）。受けた要求の行（小文字）を
/// 受けた順に channel に送る。答えは本文の長さ（`Content-Length`）と `Connection: close` を付けて返す。
pub fn scripted(answers: Vec<(&'static str, String)>) -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let (lines, received) = mpsc::channel();
    std::thread::spawn(move || {
        for (head, body) in answers {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let _ = lines.send(first.trim_end().to_ascii_lowercase());
            let _ = stream.write_all(
                format!(
                    "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            );
        }
    });
    (url, received)
}
