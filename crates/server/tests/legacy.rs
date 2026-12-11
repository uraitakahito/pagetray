//! 送り手の新しい名（`sessionIssuer`・`sessionRef`）と、古い名（`actorIssuer`・`actorRef`）。3.1.0 は両方を受けた。4.0.0 は
//! 古い名が 1 つでもあれば 400 で断り（何も置かず、castlist にも聞かない）、断った要求を数えて（`/healthz` の
//! `legacySenderQueries`）server.log に `legacy-sender-query` の行を書く。答えと新着の知らせの `sender` は `session` だけを載せる
//! （古い名 `actor` は落とした）。artifact-shelf 2.0.0 と同じ決まり。
mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::castlist::{Fake, NAME_A, SESSION_A};
use common::server::Server;
use common::{App, error_type, get, message, remove_db, temp_db};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const NEW_A: &str = "sessionIssuer=tpm&sessionRef=claude.session%3Aa";
const OLD_A: &str = "actorIssuer=tpm&actorRef=claude.session%3Aa";
const REFUSED: &str =
    "古い名 actorIssuer・actorRef は、4.0.0 から受けない。sessionIssuer と sessionRef を使う";

async fn legacy_count(app: &App) -> i64 {
    let (status, _, json) = app.json("/healthz").await;
    assert_eq!(status, StatusCode::OK, "{json}");
    json["legacySenderQueries"]
        .as_i64()
        .unwrap_or_else(|| panic!("{json}"))
}

/// 新しい名で置けば、答えの `sender` は `session` だけを持つ（古い名 `actor` は無い）。一覧の行も同じ。数は足さない。
#[tokio::test]
async fn the_new_names_place_a_sender_without_the_old_field() {
    let fake = Fake::start().await;
    let app = App::with_castlist(&fake.url).await;
    let (status, _, json) = app.put_message("p", "m-1", NEW_A, message()).await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert_eq!(json["sender"]["ref"], "claude.session:a", "{json}");
    assert_eq!(json["sender"]["session"]["id"], SESSION_A, "{json}");
    assert!(json["sender"].get("actor").is_none(), "{json}");
    let (_, _, json) = app.json("/api/messages").await;
    let sender = &json["messages"][0]["sender"];
    assert_eq!(sender["session"]["name"], NAME_A, "{json}");
    assert!(sender.get("actor").is_none(), "{json}");
    assert_eq!(legacy_count(&app).await, 0);
}

/// 古い名が 1 つでもあれば（古い名だけ・新しい名と同じ値で並べても・片方だけでも）400 `ValidationException` で、
/// `fieldList` の path は古い名（`actorRef` があれば `/actorRef`、無ければ `/actorIssuer`）。何も置かず、castlist にも聞かない。
/// 断った要求は、みな数える。
#[tokio::test]
async fn any_old_name_is_refused_without_placing_anything() {
    let fake = Fake::start().await;
    let app = App::with_castlist(&fake.url).await;
    let cases = [
        (OLD_A.to_owned(), "/actorRef"),
        (format!("{NEW_A}&{OLD_A}"), "/actorRef"),
        ("actorRef=claude.session%3Aa".to_owned(), "/actorRef"),
        ("actorIssuer=tpm".to_owned(), "/actorIssuer"),
        (format!("{NEW_A}&actorIssuer=tpm"), "/actorIssuer"),
    ];
    for (n, (sender, path)) in cases.iter().enumerate() {
        let (status, headers, json) = app.put_message("p", "m-1", sender, message()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{sender}: {json}");
        assert_eq!(error_type(&headers), "ValidationException", "{json}");
        assert_eq!(json["message"], REFUSED, "{sender}: {json}");
        assert_eq!(json["fieldList"][0]["path"], *path, "{sender}: {json}");
        assert_eq!(json["fieldList"][0]["message"], REFUSED, "{sender}: {json}");
        assert_eq!(legacy_count(&app).await, n as i64 + 1, "{sender}");
    }
    // 渡した側の書き込み（castlist に聞かない状態）でも断る。
    let mut delivered = message();
    delivered["state"] = json!("delivered");
    let (status, _, json) = app.put_message("p", "m-1", OLD_A, delivered).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{json}");
    assert!(fake.requests().is_empty());
    assert_eq!(app.count("messages").await, 0);
    assert_eq!(app.count("senders").await, 0);
}

/// 新着の知らせ（SSE）の `sender` も、`session` だけを載せる。
#[tokio::test]
async fn the_event_carries_only_the_session() {
    let fake = Fake::start().await;
    let app = App::with_castlist(&fake.url).await;
    let response = app
        .app
        .clone()
        .oneshot(get("/api/events"))
        .await
        .expect("oneshot");
    let mut body = response.into_body();
    app.place_message("p", "m-1", NEW_A).await;
    let json: Value = loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame())
            .await
            .expect("5 秒で知らせが来ない")
            .expect("流れが切れた")
            .expect("流れの誤り");
        let Ok(data) = frame.into_data() else {
            continue;
        };
        let text = String::from_utf8(data.to_vec()).expect("UTF-8");
        if let Some(v) = text.lines().find_map(|l| l.strip_prefix("data: ")) {
            break serde_json::from_str(v).expect("JSON");
        }
    };
    let expected = json!({ "id": SESSION_A, "name": NAME_A, "kind": "ai" });
    assert_eq!(json["sender"]["session"], expected, "{json}");
    assert!(json["sender"].get("actor").is_none(), "{json}");
}

/// 古い名で来て断った要求は、server.log に `legacy-sender-query` の行を 1 行残す（操作と issuer。ref の値は書かない）。
/// 新しい名の要求は、行も数も足さない。
#[test]
fn a_legacy_query_leaves_a_warn_line_and_is_counted() {
    let db = temp_db("legacy");
    let mut server = Server::start_at(&db);
    let body = message().to_string();
    let put = |id: &str, sender: &str| {
        server
            .put(
                &format!("/api/projects/p/messages/{id}?{sender}"),
                "application/json",
                body.as_bytes(),
            )
            .status
    };
    assert_eq!(put("m-1", NEW_A), 201);
    assert_eq!(server.get("/healthz").json()["legacySenderQueries"], 0);
    assert_eq!(put("m-2", OLD_A), 400);
    assert_eq!(server.get("/healthz").json()["legacySenderQueries"], 1);
    let log =
        std::fs::read_to_string(db.with_file_name("logs").join("server.log")).unwrap_or_default();
    let lines: Vec<&str> = log
        .lines()
        .filter(|l| l.contains("legacy-sender-query"))
        .collect();
    assert_eq!(lines.len(), 1, "{log}");
    assert!(lines[0].contains(" WARN "), "{}", lines[0]);
    assert!(
        lines[0].contains("operation=PutMessage issuer=tpm"),
        "{}",
        lines[0]
    );
    // 行の字（request の span の後）に、ref の値は書かない（span の uri は、どの要求の行にも前から付く）。
    let after = lines[0].split("legacy-sender-query").nth(1).unwrap_or("");
    assert!(!after.contains("claude.session"), "{}", lines[0]);
    server.stop();
    remove_db(&db);
}
