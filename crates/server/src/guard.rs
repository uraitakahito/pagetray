//! 守りの層。生成した道と手の道（新着の知らせ・backup・logs）の前に、外から順に掛ける（[`crate::app_with`]。castlist の server と同じ作り）:
//!
//! 1. [`stamp`]: どの答えにも型の推し量りを止める header などを付ける（断った答えにも付く）。
//! 2. 問い合わせごとの記録の 1 行（tower-http の TraceLayer。断った物も残る）。
//! 3. [`guard`]: `Host` と `Origin` で断る。`HEAD` は `GET` と同じに答え、本文を捨てる。
//! 4. [`timeout`]: 答えの頭までに時間がかかりすぎれば 503。
//! 5. [`limit`]: 本文が [`crate::MAX_BODY`]（16 MiB）を超えれば 413。
//!
//! 断る答えは、生成した層の誤りと同じ restJson1 の形（[`reply`]）。型は定義（ai.common）の `Forbidden`・`PayloadTooLarge`・
//! `Unavailable` で、どの操作の誤りにも入っている（service の errors）。
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use http_body_util::BodyExt;

use crate::errors::reply;
use crate::i18n::{text, text_with};

/// host（pagetray を動かす機械）の中からの要求だけを受ける。
/// - `Host` が 127.0.0.1・localhost でなければ断る（外の site が名前を付け替えて届ける要求を防ぐ）。
/// - `GET`・`HEAD` のほかの要求に `Origin` が付いていれば断る（browser の中のページからは書かせない。roster と `curl` は付けない）。
///   例外は無い（一覧の UI の form が file を上げる要求を通していたが、2.0.0 で画面と一緒に無くした）。
///
/// `HEAD` は `GET` にして通し、答えの本文を捨てる（状態と header は `GET` と同じ）。生成した骨の道は `GET` だけなので、ここで揃える。
pub async fn guard(mut request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.rsplit_once(':').map_or(v, |(name, _port)| name));
    if !matches!(host, Some("127.0.0.1" | "localhost")) {
        return reply(StatusCode::FORBIDDEN, "Forbidden", &text("guard-host"));
    }
    if request.method() != Method::GET
        && request.method() != Method::HEAD
        && request.headers().contains_key(header::ORIGIN)
    {
        return reply(StatusCode::FORBIDDEN, "Forbidden", &text("guard-origin"));
    }
    let head = request.method() == Method::HEAD;
    if head {
        *request.method_mut() = Method::GET;
    }
    let response = next.run(request).await;
    if head {
        // 本文を捨てる前に、本文の大きさが決まっていれば Content-Length を付ける（GET と同じ header にする。
        // 付けずに捨てると、外の層が空の本文の 0 を付ける）。流す本文（大きさが決まらない物）は付けない。
        let (mut parts, body) = response.into_parts();
        if !parts.headers.contains_key(header::CONTENT_LENGTH)
            && let Some(len) = http_body::Body::size_hint(&body).exact()
        {
            parts
                .headers
                .insert(header::CONTENT_LENGTH, HeaderValue::from(len));
        }
        Response::from_parts(parts, Body::empty())
    } else {
        response
    }
}

/// 本文を [`crate::MAX_BODY`] まで読んでから渡す。超えれば 413 `PayloadTooLarge`（何も置かない）。
/// `Content-Length` で上限を超えると言う要求は、読まずに断る。大きさを言わずに流す要求は、上限まで読んで断る。
/// 生成した層は本文をみな読んでから引数にするので、ここで読んでおいても変わらない。
pub async fn limit(request: Request, next: Next) -> Response {
    let too_large = || {
        reply(
            StatusCode::PAYLOAD_TOO_LARGE,
            "PayloadTooLarge",
            &text_with(
                "guard-too-large",
                &[("mib", &(crate::MAX_BODY / (1024 * 1024)))],
            ),
        )
    };
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|len| len > crate::MAX_BODY as u64) {
        return too_large();
    }
    let (parts, body) = request.into_parts();
    let bytes = match http_body_util::Limited::new(body, crate::MAX_BODY)
        .collect()
        .await
    {
        Ok(collected) => collected.to_bytes(),
        Err(e) if e.is::<http_body_util::LengthLimitError>() => return too_large(),
        Err(e) => {
            tracing::warn!(error = %e, "unreadable body");
            return reply(
                StatusCode::BAD_REQUEST,
                "SerializationException",
                &text("guard-unreadable-body"),
            );
        }
    };
    next.run(Request::from_parts(parts, Body::from(bytes)))
        .await
}

/// `limit` の内に答えの頭を返せなければ、503 で返す（待っている物は捨てる）。
pub async fn timeout(State(limit): State<Duration>, request: Request, next: Next) -> Response {
    match tokio::time::timeout(limit, next.run(request)).await {
        Ok(response) => response,
        Err(_) => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "Unavailable",
            &too_slow(limit),
        ),
    }
}

/// 時間切れの文。長さは、秒で割り切れれば秒、ほかは ms（単位ごとに文を分ける。言語で語順が違うため）。
fn too_slow(limit: Duration) -> String {
    if limit.subsec_nanos() == 0 {
        text_with("guard-timeout-seconds", &[("n", &limit.as_secs())])
    } else {
        text_with("guard-timeout-ms", &[("n", &limit.as_millis())])
    }
}

/// どの答えにも、型の推し量りを止める header と、referrer を送らせない header を付ける。
/// CSP は付けない（HTML を返す道が無い。2.x では、ページの本文と file の中身の道が `sandbox` の物を付けていた）。
pub async fn stamp(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::too_slow;
    use crate::i18n::{Lang, in_lang};

    #[test]
    fn 時間切れの文は_長さを秒か_ms_で書く() {
        let ja = |d| in_lang(Lang::Ja, || too_slow(d));
        assert_eq!(
            ja(Duration::from_secs(5)),
            "時間がかかりすぎた（5 秒）。少し待ってから送り直す"
        );
        assert_eq!(
            ja(Duration::from_millis(200)),
            "時間がかかりすぎた（200 ms）。少し待ってから送り直す"
        );
        // 言語を決めない所（頼みの外）では、既定の英語。
        assert_eq!(
            too_slow(Duration::from_secs(5)),
            "Took too long (5 s). Wait a moment and send again"
        );
    }
}
