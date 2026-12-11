//! 試験の足場: 試験ごとに一時の DB を作り、Router に要求を通す。DB の決まりは、書く接続と読む接続を直に使って見る。
#![allow(dead_code)]

pub mod castlist;
pub mod server;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::BodyExt;
use pagetray_server::db::Db;
use serde_json::Value;
use tower::ServiceExt;

/// 試験の要求の Host。
pub const HOST: &str = "127.0.0.1:8806";

/// 一時の DB の path（試験ごとに別の、空の folder の中）。
pub fn temp_db(tag: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "pagetray-server-test-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("試験の folder");
    dir.join("pages.db")
}

/// DB の file と WAL の file を、folder ごと消す（temp_db が作った folder だけ）。
pub fn remove_db(path: &Path) {
    let Some(dir) = path.parent() else { return };
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    assert!(
        name.starts_with("pagetray-server-test-"),
        "temp_db の folder ではない: {}",
        dir.display()
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// 一時の DB と、それを使う Router。
pub struct App {
    pub app: Router,
    pub db: Arc<Db>,
    pub path: PathBuf,
}

impl Drop for App {
    fn drop(&mut self) {
        remove_db(&self.path);
    }
}

impl App {
    pub async fn start() -> Self {
        Self::start_with(pagetray_server::Config::default()).await
    }

    /// 守りの層の設定（時間切れの長さ）を決めて起こす。
    pub async fn start_with(config: pagetray_server::Config) -> Self {
        let path = temp_db("app");
        let db = Arc::new(Db::open(&path).await.expect("Db::open"));
        let app = pagetray_server::app_with(db.clone(), config);
        Self { app, db, path }
    }

    /// 送り手を `url`（`PAGETRAY_CASTLIST_URL` の値）の castlist に聞いて起こす。
    pub async fn with_castlist(url: &str) -> Self {
        let castlist = pagetray_server::castlist::Castlist::configure(Some(url))
            .expect("castlist の URL")
            .expect("castlist がある");
        Self::start_with(pagetray_server::Config {
            castlist: Some(castlist),
            ..Default::default()
        })
        .await
    }

    /// DB を閉じて開き直し、同じ設定の Router を作り直す（起こし直しても残るかを見る）。
    pub async fn reopen(&mut self) {
        self.db.close().await;
        self.db = Arc::new(Db::open(&self.path).await.expect("Db::open"));
        self.app = pagetray_server::app(self.db.clone());
    }

    /// 送り手の行（id の順。付随する id を出した物・付随する id・castlist のセッションの id・名・種類・答えた時刻）。
    pub async fn senders(&self) -> Vec<Sender> {
        sqlx::query_as(
            "select session_issuer, session_ref, session_id, session_name, session_kind, resolved_at
             from senders order by id",
        )
        .fetch_all(self.db.read())
        .await
        .expect("senders")
    }

    /// 要求を 1 つ通し、状態と header と本文の byte を返す。
    ///
    /// 言語を付けていない要求には、日本語を頼む（`Accept-Language: ja`）。pagetray は、言語を付けない頼みに英語で返す（AI-48）が、
    /// 試験の多くは日本語の字を見る（roster と担当が読む字）。言語の決まりを見る試験（tests/i18n.rs）は、[`App::send_raw`] で
    /// 何も足さずに送る。
    pub async fn send(&self, mut request: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
        request
            .headers_mut()
            .entry(header::ACCEPT_LANGUAGE)
            .or_insert(axum::http::HeaderValue::from_static("ja"));
        self.send_raw(request).await
    }

    /// 要求を、何も足さずに 1 つ通す（言語を付けない頼みを見る試験が使う）。
    pub async fn send_raw(&self, request: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
        let response = self.app.clone().oneshot(request).await.expect("oneshot");
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.expect("本文").to_bytes();
        (parts.status, parts.headers, bytes.to_vec())
    }

    /// `GET`。
    pub async fn get(&self, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        self.send(get(uri)).await
    }

    /// `GET` して、答えの本文を JSON に読む（読めなければ Null）。
    pub async fn json(&self, uri: &str) -> (StatusCode, HeaderMap, Value) {
        let (status, headers, body) = self.get(uri).await;
        (
            status,
            headers,
            serde_json::from_slice(&body).unwrap_or(Value::Null),
        )
    }

    /// メッセージの記録を置く・書き足す（`PUT /api/projects/{project}/messages/{id}?{query}`。本文は JSON）。
    pub async fn put_message(
        &self,
        project: &str,
        id: &str,
        query: &str,
        body: Value,
    ) -> (StatusCode, HeaderMap, Value) {
        self.send_json(json_request(
            "PUT",
            &message_uri(project, id, query),
            Some(body),
        ))
        .await
    }

    /// メッセージの記録を置き（201 を見る）、記録を返す。
    pub async fn place_message(&self, project: &str, id: &str, query: &str) -> Value {
        let (status, _, json) = self.put_message(project, id, query, message()).await;
        assert_eq!(status, StatusCode::CREATED, "{json}");
        json
    }

    /// 要求を 1 つ通し、答えの本文を JSON に読む（読めなければ Null）。
    pub async fn send_json(&self, request: Request<Body>) -> (StatusCode, HeaderMap, Value) {
        let (status, headers, body) = self.send(request).await;
        (
            status,
            headers,
            serde_json::from_slice(&body).unwrap_or(Value::Null),
        )
    }

    /// 外のキーの崩れた行の数。
    pub async fn foreign_key_violations(&self) -> i64 {
        scalar(self, "select count(*) from pragma_foreign_key_check").await
    }

    /// 表の行の数（読む接続で数える）。
    pub async fn count(&self, table: &str) -> i64 {
        scalar(self, &format!("select count(*) from {table}")).await
    }

    /// 書く接続で SQL を 1 つ流す（試験の見本を直に置く）。
    pub async fn execute(&self, sql: &str) {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(self.db.write())
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

/// 送り手の行（[`App::senders`]）。
pub type Sender = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// 1 つの値を読む SQL（読む接続）。
pub async fn scalar<T>(app: &App, sql: &str) -> T
where
    T: for<'r> sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite> + Send + Unpin,
{
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(app.db.read())
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

/// メッセージの記録を置く・書き足す道（引数の `query` は `&` でつないだ物。空でもよい）。
pub fn message_uri(project: &str, id: &str, query: &str) -> String {
    let uri = format!("/api/projects/{project}/messages/{id}");
    if query.is_empty() {
        uri
    } else {
        format!("{uri}?{query}")
    }
}

/// メッセージの記録の、要る欄だけの本文（まだ届いていない）。
pub fn message() -> Value {
    serde_json::json!({
        "heading": "request",
        "from": "t-1.swe.1",
        "to": "tpm",
        "text": "本文",
        "sentAt": "2026-11-24T00:00:00Z",
        "state": "waiting",
    })
}

pub fn get(path: &str) -> Request<Body> {
    Request::get(path)
        .header(header::HOST, HOST)
        .body(Body::empty())
        .unwrap()
}

/// 誤りの種類（header `X-Amzn-Errortype`）。
pub fn error_type(headers: &HeaderMap) -> &str {
    headers
        .get("x-amzn-errortype")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
}

/// 生成した層の外が返す誤りの形（種類の header・JSON の本文の `message`）を見て、`message` を返す。
pub fn refused(headers: &HeaderMap, body: &[u8], kind: &str) -> String {
    let text = String::from_utf8_lossy(body);
    assert_eq!(error_type(headers), kind, "{text}");
    assert_eq!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/json"),
        "{text}"
    );
    let json: Value = serde_json::from_slice(body).unwrap_or_else(|e| panic!("{e}: {text}"));
    let message = json["message"].as_str().unwrap_or_else(|| panic!("{text}"));
    assert!(!message.is_empty());
    message.to_owned()
}

/// JSON の本文の要求（`None` なら本文も `Content-Type` も付けない）。
pub fn json_request(method: &str, uri: &str, body: Option<Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, HOST);
    match body {
        Some(body) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

/// 答えの JSON の欄の名（並べた物）。
pub fn keys(json: &Value) -> Vec<String> {
    let mut keys: Vec<String> = json
        .as_object()
        .unwrap_or_else(|| panic!("{json}"))
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}
