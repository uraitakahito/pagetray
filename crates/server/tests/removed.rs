//! 2.x のページと file の操作（3.0.0 で artifact-shelf に移した）は、もう無い。11 の操作の道は、生成した層が
//! 404 `UnknownOperationException` で答える（知らない道と同じ）。ページの本文と file の中身の道（手の道）も 404。
//! どれも何も置かず、何も知らせない。
mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use common::{App, HOST, error_type};

/// 前の操作（名・method・道・本文の Content-Type）。
const REMOVED: [(&str, &str, &str, Option<&str>); 11] = [
    (
        "CreatePage",
        "POST",
        "/api/projects/p/keys/K-1/kinds/plan/pages?role=tpm",
        Some("text/html"),
    ),
    ("ListPages", "GET", "/api/pages?project=p", None),
    (
        "SetReplyState",
        "PUT",
        "/api/projects/p/keys/K-1/kinds/plan/pages/1/reply",
        Some("application/json"),
    ),
    (
        "AddReviewMarks",
        "POST",
        "/api/projects/p/keys/K-1/kinds/review/pages/1/review",
        Some("application/json"),
    ),
    ("DeletePages", "DELETE", "/api/pages?project=p", None),
    (
        "CreateFile",
        "POST",
        "/api/projects/p/keys/K-1/files?name=a.png&role=tpm",
        Some("image/png"),
    ),
    ("ListFiles", "GET", "/api/files?project=p", None),
    ("DeleteFiles", "DELETE", "/api/files?project=p", None),
    ("GetPageFacets", "GET", "/api/pages/facets", None),
    (
        "ListReviews",
        "GET",
        "/api/reviews?target=%2Fp%2FK-1%2Fplan-1.html",
        None,
    ),
    ("GetFileRules", "GET", "/api/files/rules", None),
];

#[tokio::test]
async fn the_removed_operations_are_unknown() {
    let app = App::start().await;
    for (name, method, uri, content_type) in REMOVED {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, HOST);
        let body = match content_type {
            Some(t) => {
                builder = builder.header(header::CONTENT_TYPE, t);
                Body::from(if t == "application/json" { "{}" } else { "x" })
            }
            None => Body::empty(),
        };
        let (status, headers, body) = app.send(builder.body(body).unwrap()).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{name}: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(error_type(&headers), "UnknownOperationException", "{name}");
    }
    assert_eq!(app.count("messages").await, 0);
    assert_eq!(app.count("senders").await, 0);
}

/// ページの本文（`/<project>/<key>/<kind>-<n>.html`）と file の中身（`/<project>/<key>/files/<語>-<n>.<拡張子>`）の道も無い。
/// 生成した層の知らない道と同じ 404。HTML は返さない。
#[tokio::test]
async fn the_page_body_and_file_paths_are_not_found() {
    let app = App::start().await;
    for path in ["/p/K-1/plan-1.html", "/p/K-1/files/shot-1.png"] {
        let (status, headers, body) = app.get(path).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{path}: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(error_type(&headers), "UnknownOperationException", "{path}");
        let content_type = headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(!content_type.starts_with("text/html"), "{path}");
        assert!(
            headers.get(header::CONTENT_SECURITY_POLICY).is_none(),
            "{path}"
        );
    }
}
