//! 新着の知らせ（SSE。`GET /api/events`）。メッセージの記録を置く・書き足すと `event: message-record`（替わらなかった時も）。
//! 中身は、API の答えと同じ camelCase の記録。遅れて取りこぼした聞き手は、捨てた分を飛ばして続ける（容量 64）。
//! 中身と書き足しの知らせの細かい決まりは tests/messages.rs が見る。2.x のページ・file・返事・印の知らせ（名の無い event・
//! `file`・`reply`・`review`）は、3.0.0 で artifact-shelf に移した。

mod common;

use std::time::Duration;

use axum::body::Body;
use axum::http::{StatusCode, header};
use common::{App, get, message};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

/// 聞き始める。200・`text/event-stream` を見て、本文（流れ続ける物）を返す。
async fn listen(s: &App) -> Body {
    let response = s
        .app
        .clone()
        .oneshot(get("/api/events"))
        .await
        .expect("oneshot");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    response.into_body()
}

/// 次の event（名と、data の JSON）。keep-alive の注釈（`:` で始まる行）は読み飛ばす。5 秒で来なければ落ちる。
async fn next(body: &mut Body) -> (Option<String>, Value) {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame())
            .await
            .expect("5 秒で知らせが来ない")
            .expect("流れが切れた")
            .expect("流れの誤り");
        let Ok(data) = frame.into_data() else {
            continue;
        };
        let text = String::from_utf8(data.to_vec()).expect("UTF-8");
        let mut name = None;
        let mut json = None;
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("event: ") {
                name = Some(v.to_owned());
            } else if let Some(v) = line.strip_prefix("data: ") {
                json = Some(serde_json::from_str(v).unwrap_or_else(|e| panic!("{e}: {v}")));
            }
        }
        if let Some(json) = json {
            return (name, json);
        }
    }
}

/// まだ何も来ていないか（200 ms 待つ）。
async fn quiet(body: &mut Body) {
    let waited = tokio::time::timeout(Duration::from_millis(200), body.frame()).await;
    assert!(waited.is_err(), "知らせが来た: {waited:?}");
}

#[tokio::test]
async fn a_put_is_pushed_to_listeners() {
    let s = App::start().await;
    let mut body = listen(&s).await;
    let made = s.place_message("p", "m-1", "").await;
    let (name, json) = next(&mut body).await;
    assert_eq!(name.as_deref(), Some("message-record"));
    assert_eq!(json["project"], "p");
    assert_eq!(json["id"], "m-1");
    assert_eq!(json, made);
    // 中身は、一覧の行と同じ記録（camelCase。時刻も同じ字）。
    let (_, _, listed) = s.json("/api/messages?project=p").await;
    assert_eq!(json, listed["messages"][0]);
    assert!(json["createdAt"].is_string(), "{json}");
}

#[tokio::test]
async fn refused_writes_push_nothing() {
    let s = App::start().await;
    let mut body = listen(&s).await;
    let mut bad = message();
    bad["state"] = json!("done");
    let (status, _, _) = s.put_message("p", "m-1", "", bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = s.put_message("api", "m-1", "", message()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    quiet(&mut body).await;
    // 次に置いた物が、次の知らせ。
    s.place_message("p", "m-2", "").await;
    let (name, json) = next(&mut body).await;
    assert_eq!(name.as_deref(), Some("message-record"));
    assert_eq!(json["id"], "m-2");
}

#[tokio::test]
async fn a_lagging_listener_drops_what_it_missed_and_goes_on() {
    let s = App::start().await;
    let mut body = listen(&s).await;
    // 読まずに 70 件。覚えておけるのは新しい 64 件なので、初めの 6 件は捨てる。
    for n in 1..=70 {
        s.place_message("p", &format!("m-{n}"), "").await;
    }
    let (_, json) = next(&mut body).await;
    assert_eq!(json["id"], "m-7");
    for n in 8..=70 {
        let (_, json) = next(&mut body).await;
        assert_eq!(json["id"], format!("m-{n}"));
    }
    s.place_message("p", "m-71", "").await;
    let (_, json) = next(&mut body).await;
    assert_eq!(json["id"], "m-71");
}

#[tokio::test]
async fn every_listener_hears_each_put() {
    let s = App::start().await;
    let mut a = listen(&s).await;
    let mut b = listen(&s).await;
    s.place_message("p", "m-1", "").await;
    assert_eq!(next(&mut a).await.1["id"], "m-1");
    assert_eq!(next(&mut b).await.1["id"], "m-1");
}
