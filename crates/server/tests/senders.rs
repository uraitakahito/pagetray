//! 送り手の記録（処理より先に書く）。メッセージの記録を「送った側」が置く時（状態が `waiting`・`carried`）に、
//! 付随する id（`sessionIssuer`・`sessionRef`。古い名 `actorIssuer`・`actorRef` は tests/legacy.rs）で castlist に送り手を聞き（生成した castlist の client。TLS の無い HTTP/1.1・1 秒・
//! 送り直さない）、その答えを残す。castlist は、試験の中で待ち受ける偽物（common/castlist.rs）。
//! 決まりは docs/src/api.md の「送り手」。書き足しと送り手の決まり（送った側の書き込みだけ）は tests/messages.rs が見る。
//! 2.x では、ページと file を置く時にも同じ決まりで聞いていた（3.0.0 で artifact-shelf に移した）。
mod common;

use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::castlist::{
    ACTOR_A, ACTOR_B, AS_OF, AS_OF_STORED, Fake, NAME_A, NAME_B, Reply, answer, closed_url,
};
use common::{App, error_type, json_request, message, message_uri, scalar};
use http_body_util::BodyExt;
use pagetray_server::castlist::Castlist;
use serde_json::{Value, json};
use tower::ServiceExt;

const AS_A: &str = "sessionIssuer=tpm&sessionRef=claude.session%3Aa";
const AS_PM: &str = "sessionIssuer=tpm&sessionRef=tpm.person%3Apm";
const NOBODY: &str = "sessionIssuer=tpm&sessionRef=claude.session%3Anobody";

/// 何も残っていないか（メッセージの記録・送り手）。
async fn nothing_stored(app: &App) {
    assert_eq!(app.count("messages").await, 0, "messages");
    assert_eq!(app.count("senders").await, 0, "senders");
}

/// 送った側の記録を置く（id `m-1`。`project` と付随する id は引数）。
async fn put(app: &App, project: &str, actor: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
    app.put_message(project, "m-1", actor, message()).await
}

/// 聞けない時の答え: 503 `Unavailable`。`message` は「castlist に聞けない」で始まる。
fn assert_unavailable(status: StatusCode, headers: &axum::http::HeaderMap, json: &Value) {
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{json}");
    assert_eq!(error_type(headers), "Unavailable", "{json}");
    assert!(
        json["message"]
            .as_str()
            .unwrap_or("")
            .starts_with("castlist に聞けない"),
        "{json}"
    );
}

#[tokio::test]
async fn a_message_from_a_known_sender_keeps_the_answer() {
    let fake = Fake::start().await;
    let app = App::with_castlist(&fake.url).await;
    let (status, _, json) = put(&app, "p", AS_A).await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert_eq!(
        json["sender"],
        json!({
            "issuer": "tpm",
            "ref": "claude.session:a",
            "session": { "id": ACTOR_A, "name": NAME_A, "kind": "ai" },
            "actor": { "id": ACTOR_A, "name": NAME_A, "kind": "ai" },
            "resolvedAt": AS_OF,
        })
    );
    // 答えた時刻（asOf）は、pagetray の残す字（24 字）で残す。
    assert_eq!(
        app.senders().await,
        [(
            "tpm".to_owned(),
            "claude.session:a".to_owned(),
            Some(ACTOR_A.to_owned()),
            Some(NAME_A.to_owned()),
            Some("ai".to_owned()),
            Some(AS_OF_STORED.to_owned()),
        )]
    );
    // 記録は、足した送り手の行を指す。行を足した時刻も残す字。
    let pointed: i64 = scalar(
        &app,
        "select count(*) from messages m join senders s on s.id = m.sender_id",
    )
    .await;
    assert_eq!(pointed, 1);
    let created_at: String = scalar(&app, "select created_at from senders").await;
    assert_eq!(created_at.len(), 24, "{created_at}");
    assert!(created_at.ends_with('Z'), "{created_at}");

    let (status, _, json) = app.put_message("p", "m-2", AS_PM, message()).await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert_eq!(json["sender"]["session"]["id"], ACTOR_B);
    assert_eq!(json["sender"]["session"]["name"], NAME_B);
    assert_eq!(json["sender"]["session"]["kind"], "human");
    assert_eq!(fake.requests().len(), 2);
}

/// 送り手の行は、記録を置くたびに 1 行足す（同じ送り手でもまとめない）。
#[tokio::test]
async fn every_put_adds_its_own_sender_row() {
    let fake = Fake::start().await;
    let app = App::with_castlist(&fake.url).await;
    for id in ["m-1", "m-2"] {
        app.place_message("p", id, AS_A).await;
    }
    assert_eq!(app.senders().await.len(), 2);
    let distinct: i64 = scalar(&app, "select count(distinct sender_id) from messages").await;
    assert_eq!(distinct, 2);
}

/// castlist への要求: `POST /api/sessions/resolve`、`Host: 127.0.0.1`（castlist はほかの Host を断る。つなぐ先の名が
/// localhost でも）、`Origin` は付けない、本文は issuer と refs。
#[tokio::test]
async fn castlist_is_asked_as_127_0_0_1_without_an_origin() {
    let fake = Fake::start().await;
    let app = App::with_castlist(&format!("http://localhost:{}", fake.port)).await;
    app.place_message("p", "m-1", AS_A).await;
    let requests = fake.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    let (head, body) = requests[0].split_once("\r\n\r\n").unwrap();
    let mut lines = head.split("\r\n");
    assert_eq!(lines.next(), Some("POST /api/sessions/resolve HTTP/1.1"));
    let headers: Vec<(String, String)> = lines
        .map(|l| {
            let (name, value) = l.split_once(':').unwrap();
            (name.to_ascii_lowercase(), value.trim().to_owned())
        })
        .collect();
    let value = |name: &str| {
        headers
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(value("host"), ["127.0.0.1"], "{head}");
    assert!(value("origin").is_empty(), "{head}");
    assert_eq!(value("content-type"), ["application/json"], "{head}");
    let body: Value = serde_json::from_str(body).unwrap();
    assert_eq!(
        body,
        json!({ "issuer": "tpm", "refs": ["claude.session:a"] })
    );
}

#[tokio::test]
async fn when_castlist_is_not_listening_nothing_is_stored() {
    let app = App::with_castlist(&closed_url()).await;
    let (status, headers, json) = put(&app, "p", AS_A).await;
    assert_unavailable(status, &headers, &json);
    nothing_stored(&app).await;
}

/// castlist が 1 秒で答えなければ、待たずに断る。送り直さない（castlist に聞くのは 1 度だけ）。
#[tokio::test]
async fn when_castlist_is_too_slow_nothing_is_stored() {
    let fake = Fake::slow(Duration::from_millis(1500)).await;
    let app = App::with_castlist(&fake.url).await;
    let started = Instant::now();
    let (status, headers, json) = put(&app, "p", AS_A).await;
    let took = started.elapsed();
    assert_unavailable(status, &headers, &json);
    assert!(took >= Duration::from_millis(900), "{took:?}");
    assert!(took < Duration::from_millis(1400), "{took:?}");
    nothing_stored(&app).await;
    // 答えの遅い castlist が、後から 2 度目を受けていないか（送り直していないか）。
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(fake.requests().len(), 1);
}

/// 200 でない答えは、聞けなかったとする（送り直さない。castlist の 503 は @retryable だが、1 度だけ聞く）。
#[tokio::test]
async fn when_castlist_answers_an_error_nothing_is_stored() {
    for code in [400, 403, 500, 503] {
        let fake = Fake::answering(code).await;
        let app = App::with_castlist(&fake.url).await;
        let (status, headers, json) = put(&app, "p", AS_A).await;
        assert_unavailable(status, &headers, &json);
        nothing_stored(&app).await;
        assert_eq!(fake.requests().len(), 1, "{code}: 送り直した");
    }
}

/// 読めない答え・形の合わない答えは、聞けなかったとする。
#[tokio::test]
async fn when_the_answer_is_unreadable_nothing_is_stored() {
    let known =
        r#"{"id":"019a0000-0000-7000-8000-00000000000a","name":"t-23zs.swe.1","kind":"ai"}"#;
    let with_session = |session: &str| {
        format!(
            r#"{{"asOf":"{AS_OF}","results":[{{"ref":"claude.session:a","session":{session}}}]}}"#
        )
    };
    for body in [
        "not json".to_owned(),
        "{}".to_owned(),
        // 聞いていない送り手の答え。
        format!(
            r#"{{"asOf":"{AS_OF}","results":[{{"ref":"claude.session:b","session":{known}}}]}}"#
        ),
        // 時刻の無い答え・読めない時刻。
        format!(r#"{{"results":[{{"ref":"claude.session:a","session":{known}}}]}}"#),
        with_session(known).replace(AS_OF, "yesterday"),
        // id に、URL を壊す字がある・id が無い。
        with_session(&known.replace("019a0000-", "../")),
        with_session(r#"{"name":"t-23zs.swe.1","kind":"ai"}"#),
        // 欄の無い session（生成した client は空の字で埋める。castlist 4.1.0 の取り決めでは、空も無いのと同じく読めない）。
        with_session("{}"),
        with_session(r#"{"id":"019a0000-0000-7000-8000-00000000000a","name":"t-23zs.swe.1"}"#),
        // 種類が ai・human でない。
        with_session(&known.replace(r#""ai""#, r#""robot""#)),
        // 名が空・129 字・制御字を持つ。
        with_session(&known.replace("t-23zs.swe.1", "")),
        with_session(&known.replace("t-23zs.swe.1", &"a".repeat(129))),
        with_session(&known.replace("t-23zs.swe.1", "a\\u0007b")),
    ] {
        let fake = Fake::body(body.clone()).await;
        let app = App::with_castlist(&fake.url).await;
        let (status, headers, json) = put(&app, "p", AS_A).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}: {json}");
        assert_unavailable(status, &headers, &json);
        nothing_stored(&app).await;
    }
    // 128 字の名は受ける。
    let long = "a".repeat(128);
    let fake = Fake::body(with_session(&known.replace("t-23zs.swe.1", &long))).await;
    let app = App::with_castlist(&fake.url).await;
    let (status, _, json) = put(&app, "p", AS_A).await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert_eq!(json["sender"]["session"]["name"], long);
}

/// chunked の答えも読む。
#[tokio::test]
async fn a_chunked_answer_is_read() {
    let fake = Fake::with(Duration::ZERO, |asked| {
        Reply::Chunked(answer(asked).to_string())
    })
    .await;
    let app = App::with_castlist(&fake.url).await;
    let (status, _, json) = put(&app, "p", AS_A).await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert_eq!(json["sender"]["session"]["name"], NAME_A);
}

/// castlist に登録の無い送り手は 400 `ValidationException`（castlist の PutEvent が、引けない `by` を 400 にするのと同じ）。
/// 何も残さない。
///
/// 別の repo の roster が、この文の日本語の字の頭（「castlist に登録の無い送り手」）で見分けている（roster の
/// cli/src/commands/store.ts の `UNREGISTERED`。roster は、いつも `Accept-Language: ja` を付ける）。字を替えない
/// （訳の file は crates/server/locales/ja/main.ftl の `sender-unregistered`。写しは tests/locales.rs）。
/// `fieldList` の `message` にも、同じ字を入れる。
#[tokio::test]
async fn a_sender_castlist_does_not_know_is_refused() {
    let fake = Fake::start().await;
    let app = App::with_castlist(&fake.url).await;
    let (status, headers, json) = put(&app, "p", NOBODY).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{json}");
    assert_eq!(error_type(&headers), "ValidationException", "{json}");
    assert!(
        json["message"]
            .as_str()
            .unwrap_or("")
            .starts_with("castlist に登録の無い送り手"),
        "{json}"
    );
    assert_eq!(
        json["message"],
        "castlist に登録の無い送り手（claude.session:nobody）"
    );
    assert_eq!(json["fieldList"][0]["path"], "/sessionRef", "{json}");
    assert_eq!(json["fieldList"][0]["message"], json["message"], "{json}");
    assert_eq!(fake.requests().len(), 1);
    nothing_stored(&app).await;
}

/// 付随する id を書かなければ、送り手の行を作らず、答えに `sender` は出ない（castlist にも聞かない）。
#[tokio::test]
async fn without_actor_params_nothing_about_the_sender_is_kept() {
    let app = App::with_castlist(&closed_url()).await;
    let (status, _, json) = put(&app, "p", "").await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert!(json.get("sender").is_none(), "{json}");
    assert_eq!(app.count("senders").await, 0);
    let sender_id: Option<i64> = scalar(&app, "select sender_id from messages").await;
    assert_eq!(sender_id, None);
}

/// castlist を待つ間、書く接続を握らない。castlist が 900 ms かかる時に 10 件を同時に置いても、
/// その間の読む要求（一覧）と、送り手の無い置く要求は待たされない。
#[tokio::test]
async fn waiting_for_castlist_does_not_hold_the_write_connection() {
    let fake = Fake::slow(Duration::from_millis(900)).await;
    let app = App::with_castlist(&fake.url).await;
    app.place_message("p", "first", "").await;
    let mut puts = Vec::new();
    for i in 0..10 {
        let router = app.app.clone();
        puts.push(tokio::spawn(async move {
            let request = json_request(
                "PUT",
                &message_uri("p", &format!("m-{i}"), AS_A),
                Some(message()),
            );
            let response = router.oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }));
    }
    // 10 件が castlist を待ち始めるまで。
    tokio::time::sleep(Duration::from_millis(150)).await;
    let started = Instant::now();
    let (status, _, _) = app.get("/api/messages").await;
    let read = started.elapsed();
    assert_eq!(status, StatusCode::OK);
    assert!(
        read < Duration::from_millis(200),
        "読むのが {read:?} 待った"
    );
    let started = Instant::now();
    app.place_message("p", "second", "").await;
    let placed = started.elapsed();
    assert!(
        placed < Duration::from_millis(200),
        "置くのが {placed:?} 待った"
    );
    for put in puts {
        let (status, json) = put.await.unwrap();
        assert_eq!(status, StatusCode::CREATED, "{json}");
        assert_eq!(json["sender"]["session"]["name"], NAME_A, "{json}");
    }
    assert_eq!(app.count("senders").await, 10);
    assert_eq!(fake.requests().len(), 10);
}

// --- castlist の居場所（PAGETRAY_CASTLIST_URL）---

const API: &str = "http://castlist.box:8080";

#[test]
fn only_http_host_and_port_is_taken() {
    for ok in [
        "http://127.0.0.1:8802",
        "http://127.0.0.1:8802/",
        "http://192.168.64.1:8802",
        "http://localhost:8802",
        "http://castlist.box:8080",
    ] {
        let c = Castlist::configure(Some(ok))
            .unwrap_or_else(|e| panic!("{ok}: {e}"))
            .unwrap();
        assert_eq!(c.api(), ok.trim_end_matches('/'));
    }
    for ng in [
        "127.0.0.1:8802",
        "https://127.0.0.1:8802",
        "http://127.0.0.1",
        "http://127.0.0.1:",
        "http://127.0.0.1:x",
        "http://127.0.0.1:8802/v1",
        "http://a@127.0.0.1:8802",
        "http://127.0.0.1:8802?x",
        "http://127.0.0.1:99999",
        "http://127.0.0.1:0",
        "http://:8802",
    ] {
        let api = Castlist::configure(Some(ng)).map(|_| ());
        assert!(
            api.as_ref()
                .is_err_and(|e| e.contains("PAGETRAY_CASTLIST_URL") && e.contains(ng)),
            "{ng}: {api:?}"
        );
    }
}

/// castlist の URL が無ければ（空でも）、castlist に聞かない。
#[test]
fn without_the_api_url_there_is_no_castlist() {
    for api in [None, Some("")] {
        assert!(Castlist::configure(api).unwrap().is_none(), "{api:?}");
    }
    assert_eq!(Castlist::configure(Some(API)).unwrap().unwrap().api(), API);
}
