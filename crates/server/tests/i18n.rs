//! 外に出す文の言語（AI-48）。pagetray は、頼みの `Accept-Language` を見て、誤りの文を日本語か英語で返す。
//! - 並びを前から見て、初めに当たった `ja`・`en`。header が無い・`*`・どちらでもない言語は、英語。
//! - 守りの層（Host・Origin・本文の上限・時間切れ）と手の道と handler が断る文も、同じ決まりで返す。
//! - 起こす binary の使い方の行は、頼みが無いので、環境の言語（`LC_ALL` → `LC_MESSAGES` → `LANG`）で出す。
//! - 誤りの種類（`X-Amzn-Errortype`）と状態の数は、言語で変わらない。
//!
//! ほかの試験は、共通の送り方（tests/common の `App::send`）が日本語を頼む。ここは `App::send_raw` で、何も足さずに送る。
mod common;

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use common::castlist::{Fake, closed_url};
use common::{App, HOST, error_type, get, json_request, message, message_uri};
use serde_json::Value;

/// 要求に言語を付ける。
fn in_language(mut request: Request<Body>, language: &'static str) -> Request<Body> {
    request
        .headers_mut()
        .insert(header::ACCEPT_LANGUAGE, language.parse().unwrap());
    request
}

/// 何も足さずに送り、状態・誤りの種類・`message` を返す。
async fn refused(app: &App, request: Request<Body>) -> (StatusCode, String, String) {
    let (status, headers, bytes) = app.send_raw(request).await;
    let body = String::from_utf8_lossy(&bytes).into_owned();
    let json: Value = serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {body}"));
    let message = json["message"].as_str().unwrap_or_else(|| panic!("{body}"));
    (status, error_type(&headers).to_owned(), message.to_owned())
}

/// 断られる要求（Host が違う）。
fn foreign_host() -> Request<Body> {
    Request::get("/healthz")
        .header(header::HOST, "evil.example")
        .body(Body::empty())
        .unwrap()
}

const HOST_JA: &str = "Host は 127.0.0.1 か localhost だけを受ける";
const HOST_EN: &str = "Only Host 127.0.0.1 or localhost is accepted";

#[tokio::test]
async fn 言語を付けない頼みには_英語で返す() {
    let app = App::start().await;
    let (status, kind, message) = refused(&app, foreign_host()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(kind, "Forbidden");
    assert_eq!(message, HOST_EN);
}

#[tokio::test]
async fn 頼みの言語の並びを前から見て_初めに当たった言語で返す() {
    let app = App::start().await;
    for (language, want) in [
        ("ja", HOST_JA),
        ("ja-JP", HOST_JA),
        ("ja,en;q=0.9", HOST_JA),
        ("en", HOST_EN),
        ("en-US,ja;q=0.8", HOST_EN),
        ("fr-CH, fr;q=0.9, ja;q=0.8", HOST_JA),
        ("fr", HOST_EN),
        ("*", HOST_EN),
    ] {
        let (status, kind, message) = refused(&app, in_language(foreign_host(), language)).await;
        // 状態と種類は、言語で変わらない。
        assert_eq!(status, StatusCode::FORBIDDEN, "{language}");
        assert_eq!(kind, "Forbidden", "{language}");
        assert_eq!(message, want, "{language}");
    }
}

/// メッセージの記録を置く要求（project・付随する id は引数）。
fn put(project: &str, query: &str) -> Request<Body> {
    json_request("PUT", &message_uri(project, "m-1", query), Some(message()))
}

/// 断られない、ふつうの置く要求。
fn plain_put() -> Request<Body> {
    put("p", "")
}

fn write_with_origin() -> Request<Body> {
    let mut request = plain_put();
    request
        .headers_mut()
        .insert(header::ORIGIN, format!("http://{HOST}").parse().unwrap());
    request
}

#[tokio::test]
async fn origin_の付いた書く要求を断る文も_頼みの言語で返す() {
    let app = App::start().await;
    let (_, kind, message) = refused(&app, write_with_origin()).await;
    assert_eq!(kind, "Forbidden");
    assert_eq!(message, "Pages in the browser cannot write");
    let (_, _, message) = refused(&app, in_language(write_with_origin(), "ja")).await;
    assert_eq!(message, "browser の中のページからは書けない");
}

/// 上限を超えると言う要求（`Content-Length` だけが大きい。読まずに断られる）。
fn too_large() -> Request<Body> {
    let mut request = plain_put();
    request.headers_mut().insert(
        header::CONTENT_LENGTH,
        (pagetray_server::MAX_BODY + 1).to_string().parse().unwrap(),
    );
    request
}

#[tokio::test]
async fn 本文の上限を超えた時の文も_頼みの言語で返す() {
    let app = App::start().await;
    let (status, kind, message) = refused(&app, too_large()).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(kind, "PayloadTooLarge");
    assert_eq!(message, "The body is too large (up to 16 MiB)");
    let (_, _, message) = refused(&app, in_language(too_large(), "ja")).await;
    assert_eq!(message, "本文が大きすぎる（16 MiB まで）");
}

#[tokio::test]
async fn 時間切れの文も_頼みの言語で返す() {
    // 時間切れを短くし、1 本だけの書く接続を握って置く操作を待たせる（tests/guard.rs の時間切れの試験と同じ）。
    let app = App::start_with(pagetray_server::Config {
        timeout: Duration::from_millis(200),
        ..Default::default()
    })
    .await;
    let held = app.db.write().acquire().await.expect("書く接続");
    let (status, kind, message) = refused(&app, plain_put()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(kind, "Unavailable");
    assert_eq!(
        message,
        "Took too long (200 ms). Wait a moment and send again"
    );
    let (_, _, message) = refused(&app, in_language(plain_put(), "ja")).await;
    assert_eq!(
        message,
        "時間がかかりすぎた（200 ms）。少し待ってから送り直す"
    );
    drop(held);
}

#[tokio::test]
async fn 混んでいる時の文も_頼みの言語で返す() {
    // 書く接続を握ったまま、時間切れ（既定）より先に、書く接続の待ちが切れる。生成した handler の返す誤りの道。
    let app = App::start().await;
    let held = app.db.write().acquire().await.expect("書く接続");
    let (status, kind, message) = refused(&app, in_language(plain_put(), "en")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(kind, "Unavailable");
    assert_eq!(message, "Busy. Wait a moment and send again");
    let (_, _, message) = refused(&app, in_language(plain_put(), "ja")).await;
    assert_eq!(message, "混んでいる。少し待ってから送り直す");
    drop(held);
}

#[tokio::test]
async fn 手の道が断る文も_頼みの言語で返す() {
    // 記録の置き場を付けない道筋（Router を直に呼ぶ試験）では、`GET /api/logs` は 404。
    let app = App::start().await;
    let (status, kind, message) = refused(&app, get("/api/logs")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(kind, "NotFound");
    assert_eq!(message, "There is no log directory");
    let (_, _, message) = refused(&app, in_language(get("/api/logs"), "ja")).await;
    assert_eq!(message, "記録の置き場が無い");
}

#[tokio::test]
async fn 共通の送り方は_日本語を頼む() {
    // ほかの試験が使う送り方（App::send）は、言語を付けていない要求に日本語を頼む（roster と同じ）。
    let app = App::start().await;
    let (_, _, body) = app.send(foreign_host()).await;
    assert!(String::from_utf8_lossy(&body).contains(HOST_JA));
    // 付けてあれば、そのまま。
    let (_, _, body) = app.send(in_language(foreign_host(), "en")).await;
    assert!(String::from_utf8_lossy(&body).contains(HOST_EN));
}

/// 頁の印（中身の字を改行で繋ぎ、16 進にした物。src/token.rs と同じ作り）。
fn token(parts: &[&str]) -> String {
    parts
        .join("\n")
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[tokio::test]
async fn 引数を断る文も_頼みの言語で返す() {
    let app = App::start().await;
    let mut dotted = message();
    dotted["key"] = serde_json::json!("..");
    for (request, en, ja) in [
        // 置けない project。
        (
            put("api", ""),
            "project cannot be ., .. or api",
            "project に .・..・api は使えない",
        ),
        // 置けない key。
        (
            json_request("PUT", &message_uri("p", "m-1", ""), Some(dotted)),
            "key cannot be . or ..",
            "key に . と .. は使えない",
        ),
        // 付随する id の片方だけ。
        (
            put("p", "sessionIssuer=tpm"),
            "Give both sessionIssuer and sessionRef (the sender), or neither",
            "sessionIssuer と sessionRef（送り手）は、両方書くか、両方書かない",
        ),
        // 送り手の古い名（4.0.0 から断る）。
        (
            put("p", "actorIssuer=tpm&actorRef=claude.session%3Aa"),
            "The old names actorIssuer and actorRef are refused from 4.0.0. Use sessionIssuer and sessionRef",
            "古い名 actorIssuer・actorRef は、4.0.0 から受けない。sessionIssuer と sessionRef を使う",
        ),
    ] {
        let (parts, body) = request.into_parts();
        let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        let again = || Request::from_parts(parts.clone(), Body::from(bytes.clone()));
        let (status, kind, message) = refused(&app, again()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{en}");
        assert_eq!(kind, "ValidationException", "{en}");
        assert_eq!(message, en);
        let (status, _, message) = refused(&app, in_language(again(), "ja")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{ja}");
        assert_eq!(message, ja);
    }
}

#[tokio::test]
async fn 頁の印を断る文も_頼みの言語で返す() {
    let app = App::start().await;
    // 崩れた印（16 進だが、字に戻せない）。
    let broken = "/api/messages?nextToken=ff";
    let (status, kind, message) = refused(&app, get(broken)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(kind, "ValidationException");
    assert_eq!(
        message,
        "Cannot read nextToken (pass the nextToken from the previous answer unchanged)"
    );
    let (_, _, message) = refused(&app, in_language(get(broken), "ja")).await;
    assert_eq!(
        message,
        "nextToken が読めない（前の答えの nextToken を、そのまま渡す）"
    );
    // ほかの検索の印（2.x のページの検索の物）。
    let at = "2026-11-24T00:00:00.000Z";
    let pages = token(&["pages", "-createdAt", at, "7"]);
    let messages = token(&["messages", "-sentAt", at, "7"]);
    for (uri, en, ja) in [
        (
            format!("/api/messages?nextToken={pages}"),
            "Cannot read nextToken (it is not a nextToken of the message search)",
            "nextToken が読めない（メッセージの検索の nextToken ではない）",
        ),
        // 並べ方の違う答えの印。
        (
            format!("/api/messages?sort=sentAt&nextToken={messages}"),
            "Pass a nextToken from an answer with the same sort",
            "nextToken は、同じ sort の答えの物を渡す",
        ),
    ] {
        let (status, kind, message) = refused(&app, get(&uri)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        assert_eq!(kind, "ValidationException", "{uri}");
        assert_eq!(message, en, "{uri}");
        let (_, _, message) = refused(&app, in_language(get(&uri), "ja")).await;
        assert_eq!(message, ja, "{uri}");
    }
}

/// castlist の知らない送り手で、メッセージの記録を置く要求。
fn from_nobody() -> Request<Body> {
    put("p", "sessionIssuer=tpm&sessionRef=claude.session%3Anobody")
}

#[tokio::test]
async fn 送り手を断る文も_頼みの言語で返す() {
    let fake = Fake::start().await;
    let app = App::with_castlist(&fake.url).await;
    let (status, kind, message) = refused(&app, from_nobody()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(kind, "ValidationException");
    assert_eq!(
        message,
        "Sender not registered in castlist (claude.session:nobody)"
    );
    // roster は、いつも日本語を頼み、この字の頭（「castlist に登録の無い送り手」）で見分ける（tests/senders.rs）。
    let (_, _, message) = refused(&app, in_language(from_nobody(), "ja")).await;
    assert_eq!(
        message,
        "castlist に登録の無い送り手（claude.session:nobody）"
    );
}

#[tokio::test]
async fn castlist_に聞けない時の文は_訳ごとの文を_頼みの言語で返す() {
    // つながらない（だれも待ち受けていない）。
    let app = App::with_castlist(&closed_url()).await;
    let (status, kind, message) = refused(&app, from_nobody()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(kind, "Unavailable");
    assert_eq!(
        message,
        "Cannot ask castlist (cannot connect). Wait a moment and send again"
    );
    let (_, _, message) = refused(&app, in_language(from_nobody(), "ja")).await;
    assert_eq!(
        message,
        "castlist に聞けない（つながらない）。少し待ってから送り直す"
    );
    // 200 でない答え（状態の数は、値として入る）。
    let fake = Fake::answering(500).await;
    let app = App::with_castlist(&fake.url).await;
    let (status, _, message) = refused(&app, from_nobody()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        message,
        "Cannot ask castlist (castlist returned 500). Wait a moment and send again"
    );
    let (_, _, message) = refused(&app, in_language(from_nobody(), "ja")).await;
    assert_eq!(
        message,
        "castlist に聞けない（castlist が 500 を返した）。少し待ってから送り直す"
    );
    // 読めない答え。
    let fake = Fake::body("{").await;
    let app = App::with_castlist(&fake.url).await;
    let (_, _, message) = refused(&app, from_nobody()).await;
    assert_eq!(
        message,
        "Cannot ask castlist (cannot read the answer). Wait a moment and send again"
    );
    let (_, _, message) = refused(&app, in_language(from_nobody(), "ja")).await;
    assert_eq!(
        message,
        "castlist に聞けない（答えが読めない）。少し待ってから送り直す"
    );
}

/// 引数を付けて起こした `pagetray-server` の、使い方の行（stderr）と終了コード。環境変数は、名指した物だけを渡す。
fn usage(env: &[(&str, &str)]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_pagetray-server"))
        .arg("--help")
        .env_clear()
        .envs(env.iter().copied())
        .output()
        .expect("pagetray-server を起こす");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).trim_end().to_owned(),
    )
}

const USAGE_JA: &str = "使い方: pagetray-server（image の中では /pagetray-server。環境変数 PAGETRAY_DB・PAGETRAY_LISTEN などで起きる。引数は取らない）";
const USAGE_EN: &str = "Usage: pagetray-server (/pagetray-server inside the image; starts from environment variables such as PAGETRAY_DB and PAGETRAY_LISTEN; takes no arguments)";

#[test]
fn 使い方の行は_環境の言語で出し_無ければ英語() {
    assert_eq!(usage(&[]), (Some(2), USAGE_EN.to_owned()));
    assert_eq!(
        usage(&[("LANG", "ja_JP.UTF-8")]),
        (Some(2), USAGE_JA.to_owned())
    );
    assert_eq!(
        usage(&[("LANG", "en_US.UTF-8")]),
        (Some(2), USAGE_EN.to_owned())
    );
    // LC_ALL → LC_MESSAGES → LANG の順に見て、初めの空でない値で決める（空でない LC_ALL は、ほかを上書きする）。
    // C・POSIX は「訳さない」の意味なので、英語。
    assert_eq!(
        usage(&[("LC_ALL", "ja_JP.UTF-8"), ("LANG", "en_US.UTF-8")]),
        (Some(2), USAGE_JA.to_owned())
    );
    assert_eq!(
        usage(&[("LC_MESSAGES", "en_US.UTF-8"), ("LANG", "ja_JP.UTF-8")]),
        (Some(2), USAGE_EN.to_owned())
    );
    assert_eq!(
        usage(&[("LC_ALL", "C"), ("LANG", "ja_JP.UTF-8")]),
        (Some(2), USAGE_EN.to_owned())
    );
    assert_eq!(
        usage(&[("LC_ALL", "POSIX"), ("LANG", "ja_JP.UTF-8")]),
        (Some(2), USAGE_EN.to_owned())
    );
    assert_eq!(
        usage(&[("LC_ALL", ""), ("LANG", "ja_JP.UTF-8")]),
        (Some(2), USAGE_JA.to_owned())
    );
    assert_eq!(
        usage(&[("LC_ALL", ""), ("LANG", "C.UTF-8")]),
        (Some(2), USAGE_EN.to_owned())
    );
}
