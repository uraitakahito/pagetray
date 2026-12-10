//! pagetray の server。
//!
//! 定義（model/）から作った骨（crates/pagetray-sdk/）に処理（handler）を入れ、守りの層（[`guard`]）を前に掛ける。
//! 手の道（Smithy の定義の外）の新着の知らせ（[`events::stream`]）と backup・logs（[`hand`]）は、同じ Router に並べる。
//! 画面は無い（2.0.0 で外した。画面は callboard が持つ）。
//! 起こす binary（src/main.rs）は、記録の file（[`runlog`]）を DB の隣の `logs/` に残す。
//! 操作: AI 同士のメッセージの記録を置く・書き足す・探す（[`messages`]。SQL は [`search`]・[`facets`]）。
//! 2.x のページと file の操作は、3.0.0 で artifact-shelf に移した。形の決まりは docs/src/api.md。
pub mod castlist;
mod checks;
pub mod db;
mod errors;
mod events;
mod facets;
mod generated;
mod guard;
mod hand;
pub mod i18n;
mod legacy;
mod messages;
mod record;
pub mod runlog;
pub mod search;
mod token;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::middleware;
use axum::routing::get;
use pagetray_sdk::error::GetHealthError;
use pagetray_sdk::output::GetHealthOutput;
use pagetray_sdk::{Pagetray, PagetrayConfig};
use tokio_util::sync::CancellationToken;
use tower_http::trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer};
use tracing::Level;

use crate::db::Db;
use crate::events::Events;
use crate::generated::Generated;
use crate::legacy::Legacy;

/// 1 つの問い合わせにかけてよい長さ。過ぎれば 503 `Unavailable` で返す（castlist と同じ）。
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// 本文の上限。超えれば守りの層が 413 `PayloadTooLarge`（[`guard::limit`]）。
pub const MAX_BODY: usize = 16 * 1024 * 1024;

/// 守りの層の設定。
#[derive(Clone)]
pub struct Config {
    /// 1 つの問い合わせにかけてよい長さ（既定は [`REQUEST_TIMEOUT`]。試験は短くする）。
    pub timeout: Duration,
    /// 送り手を聞く castlist（[`castlist::Castlist::from_env`]）。無ければ聞かずに、付随する id だけを残す。
    pub castlist: Option<castlist::Castlist>,
    /// 記録の置き場。あれば、残した記録を読む道 `GET /api/logs` が答える（無ければ 404 `NotFound`）。
    pub runlog: Option<runlog::RunLog>,
    /// 止める合図を受けた印（binary が付ける）。付いたら、新着の知らせの流れを閉じる。
    pub closing: CancellationToken,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            timeout: REQUEST_TIMEOUT,
            castlist: None,
            runlog: None,
            closing: CancellationToken::new(),
        }
    }
}

/// 動かす Router。
pub fn app(db: Arc<Db>) -> Router {
    app_with(db, Config::default())
}

/// 動かす Router。DB は、どの handler も同じ物を使う。
pub fn app_with(db: Arc<Db>, config: Config) -> Router {
    // 新着の知らせ。メッセージの記録の handler が送り、`GET /api/events` が流す。
    let events = Events::new(config.closing.clone());
    // 送り手の古い名で来た要求の数（`/healthz` が答える）。
    let legacy = Legacy::default();
    let generated = Pagetray::builder(PagetrayConfig::builder().build())
        .get_health({
            let legacy = legacy.clone();
            move |input| get_health(legacy.clone(), input)
        })
        .put_message({
            let db = db.clone();
            let castlist = config.castlist.clone();
            let events = events.clone();
            move |input| {
                messages::put_message(
                    db.clone(),
                    castlist.clone(),
                    legacy.clone(),
                    events.clone(),
                    input,
                )
            }
        })
        .list_messages({
            let db = db.clone();
            move |input| messages::list_messages(db.clone(), input)
        })
        .get_message_facets({
            let db = db.clone();
            move |input| messages::get_message_facets(db.clone(), input)
        })
        .build()
        .expect("どの操作にも handler がある");
    let generated = Generated::new(generated);
    Router::new()
        // 新着の知らせ（SSE。名指した道が、生成した層の `/api/…` より先に当たる）。
        .route("/api/events", get(events::stream).with_state(events))
        // backup と logs。
        .merge(hand::routes(db, config.runlog))
        .route_service("/api/{*rest}", generated.clone())
        .fallback_service(generated)
        .layer(middleware::from_fn(guard::limit))
        .layer(middleware::from_fn_with_state(
            config.timeout,
            guard::timeout,
        ))
        .layer(middleware::from_fn(guard::guard))
        // 頼みの言語を決める（守りの層が断る文も、その言語で返す。src/i18n.rs）。
        .layer(middleware::from_fn(i18n::scope))
        // 問い合わせごとの 1 行（記録の file にだけ書く。src/runlog.rs の init）。guard が断った物も残る。
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        // 一番外に置く。guard が断った答えにも付く。
        .layer(middleware::from_fn(guard::stamp))
}

/// 使い方の 1 行（起こす binary が、引数を付けて起こされた時に stderr に出す）。頼みが無いので、環境の言語で出す
/// （[`i18n::from_env`]）。
pub fn usage() -> String {
    let lang = i18n::from_env(|name| std::env::var(name).ok());
    i18n::text_in(lang, "usage", &[])
}

async fn get_health(
    legacy: Legacy,
    _input: pagetray_sdk::input::GetHealthInput,
) -> Result<GetHealthOutput, GetHealthError> {
    Ok(GetHealthOutput {
        status: "ok".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        // 数は起きてからなので、i64 を超えない。
        legacy_sender_queries: i64::try_from(legacy.count()).unwrap_or(i64::MAX),
    })
}

/// DB の字の時刻（RFC 3339）を、答えの時刻にする。読めなければ、その訳。
fn datetime(s: &str) -> Result<aws_smithy_types::DateTime, String> {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .ok()
        .and_then(|t| aws_smithy_types::DateTime::from_nanos(t.unix_timestamp_nanos()).ok())
        .ok_or_else(|| format!("unreadable time in the DB: {s}"))
}
