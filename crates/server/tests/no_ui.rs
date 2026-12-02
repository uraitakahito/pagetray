//! 画面は pagetray に無い（2.0.0 で外した。画面は callboard が持つ）。前の画面の道は、どれも 404。
//! API（`/api/` の下と `/healthz`）・新着の知らせ・手の道（backup・logs）は、今までどおり。
//! 2.x のページと file の道（3.0.0 で artifact-shelf に移した）が 404 なことは tests/removed.rs が見る。
mod common;

use axum::http::{StatusCode, header};
use common::App;

#[tokio::test]
async fn the_former_screen_paths_are_404_and_no_answer_is_a_screen() {
    let app = App::start().await;
    app.place_message("p", "m-1", "").await;
    for path in [
        "/",
        "/?project=p",
        "/?open=%2Fp%2FA-1%2Fplan-1.html",
        "/p/",
        "/p/A-1/",
        "/p/A-1/?kind=plan",
        "/messages",
        "/messages?state=waiting",
    ] {
        let (status, headers, body) = app.get(path).await;
        let body = String::from_utf8_lossy(&body);
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
        let content_type = headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            !content_type.starts_with("text/html"),
            "{path}: {content_type}"
        );
        assert!(!body.contains("ページの置き場"), "{path}: {body}");
        assert!(!body.contains("メッセージの記録"), "{path}: {body}");
        assert_eq!(
            headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff",
            "{path}"
        );
    }
}

#[tokio::test]
async fn the_api_still_answers() {
    let app = App::start().await;
    app.place_message("p", "m-1", "").await;
    for path in ["/healthz", "/api/messages", "/api/messages/facets"] {
        let (status, _, json) = app.json(path).await;
        assert_eq!(status, StatusCode::OK, "{path}: {json}");
    }
}
