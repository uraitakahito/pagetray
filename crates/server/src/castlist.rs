//! castlist（送り手の本当の id と名を持つ、pagetray を動かす機械の中の別のサーバー）に、送り手を聞く。
//!
//! - 聞くのは `ResolveSessions`（`POST /api/sessions/resolve`）の 1 つ。castlist の定義から作った client（crates/castlist-client/）で呼ぶ。
//! - HTTP の client は、TLS の無い HTTP/1.1（`aws-smithy-http-client` の hyper の作りの `build_http`）。castlist は同じ機械の中の
//!   `http://` だけなので、TLS の crate を build しない。接続は使い回さない（1 度ごとにつなぐ。古い接続で落ちて送り直す、が起きない）。
//! - 待つのは 1 度に [`TIMEOUT`]（つなぐ・送る・答えを読み終えるまでの全部）。送り直さない。
//! - castlist は `Host` が 127.0.0.1・localhost でない要求と、`Origin` の付いた書く要求を断る。だから、つなぐ先がどこでも
//!   `Host: 127.0.0.1` で送り、`Origin` は付けない。
use std::time::Duration;

use castlist_client::Client;
use castlist_client::config::retry::RetryConfig;
use castlist_client::config::timeout::TimeoutConfig;
use castlist_client::config::{BehaviorVersion, Config};
use castlist_client::error::SdkError;

use crate::i18n::{text, text_with};

/// 1 度に待つ長さ（つなぐ・送る・答えを読み終えるまでの全部）。過ぎれば聞けなかったとする。
pub const TIMEOUT: Duration = Duration::from_secs(1);

/// castlist の居場所と、聞く client（聞く先は `PAGETRAY_CASTLIST_URL`）。
#[derive(Clone, Debug)]
pub struct Castlist {
    /// 聞く先の `http://<host>:<port>`。
    api: String,
    client: Client,
}

/// castlist が答えたセッション（形は見てある）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub kind: String,
}

/// castlist の答え（登録のある送り手）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub session: Session,
    /// castlist が答えた時刻（答えの `asOf`。[`crate::db::stamp`] の字）。
    pub as_of: String,
}

/// castlist に聞けなかった訳。答えの文（頼みの言語。[`Unreachable::message`]）と、記録の字（[`Unreachable::log`]）を、
/// ここから別々に作る（頼みの言語の字を、記録に書かない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreachable {
    /// [`TIMEOUT`] で答えが無い。
    Timeout,
    /// つながらない。
    Unconnected,
    /// 2xx でない答え（状態の数）。
    Status(u16),
    /// 答えが読めない。
    Unreadable,
    /// 答えの形が合わない。
    Shape,
    /// 答えに、聞いた送り手が無い。
    Missing,
}

impl Unreachable {
    /// 答えの文（503 の `message`）。訳ごとに 1 文（言語で語順が違うので、訳を埋めて組まない）。
    pub fn message(self) -> String {
        match self {
            Unreachable::Timeout => text("castlist-timeout"),
            Unreachable::Unconnected => text("castlist-unconnected"),
            Unreachable::Status(status) => text_with("castlist-status", &[("status", &status)]),
            Unreachable::Unreadable => text("castlist-unreadable"),
            Unreachable::Shape => text("castlist-shape"),
            Unreachable::Missing => text("castlist-missing"),
        }
    }

    /// 記録に書く字（頼みの言語に依らない、決まった英語の字）。
    pub fn log(self) -> String {
        match self {
            Unreachable::Timeout => "no answer within 1 second".to_owned(),
            Unreachable::Unconnected => "cannot connect".to_owned(),
            Unreachable::Status(status) => format!("castlist returned {status}"),
            Unreachable::Unreadable => "cannot read the answer".to_owned(),
            Unreachable::Shape => "the answer has an unexpected shape".to_owned(),
            Unreachable::Missing => "the answer lacks the sender that was asked for".to_owned(),
        }
    }
}

impl Castlist {
    /// 環境変数（`PAGETRAY_CASTLIST_URL`）から作る（[`Castlist::configure`]）。画面の link の頭（`PAGETRAY_CASTLIST_LINK_URL`）は、
    /// 2.0.0 で画面と一緒に無くした（書いてあっても読まない）。
    pub fn from_env() -> Result<Option<Self>, String> {
        Self::configure(std::env::var("PAGETRAY_CASTLIST_URL").ok().as_deref())
    }

    /// 環境変数の値から作る。`api`（`PAGETRAY_CASTLIST_URL`）が無い・空なら、castlist に聞かない（`None`）。
    /// `http://<host>:<port>` の形でなければ断る。
    pub fn configure(api: Option<&str>) -> Result<Option<Self>, String> {
        let Some(api) = api.filter(|v| !v.is_empty()) else {
            return Ok(None);
        };
        let addr = parse_base(api).map_err(|rule| format!("PAGETRAY_CASTLIST_URL は {rule}"))?;
        let api = format!("http://{addr}");
        let http = aws_smithy_http_client::Builder::new()
            .pool_max_idle_per_host(0)
            .build_http();
        let config = Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .endpoint_url(&api)
            .http_client(http)
            .retry_config(RetryConfig::disabled())
            .timeout_config(TimeoutConfig::builder().operation_timeout(TIMEOUT).build())
            .build();
        Ok(Some(Self {
            api,
            client: Client::from_conf(config),
        }))
    }

    /// 聞く先（`http://<host>:<port>`）。
    pub fn api(&self) -> &str {
        &self.api
    }

    /// 付随する id の送り手を聞く。登録が無ければ `None`。聞けなければ（つながらない・1 秒で答えない・2xx でない・
    /// 答えが読めない・答えの形が合わない）、その訳。
    pub async fn resolve(
        &self,
        issuer: &str,
        session_ref: &str,
    ) -> Result<Option<Answer>, Unreachable> {
        let output = self
            .client
            .resolve_sessions()
            .issuer(issuer)
            .refs(session_ref)
            .customize()
            .mutate_request(|request| {
                request.headers_mut().insert("host", "127.0.0.1");
            })
            .send()
            .await
            .map_err(|e| match e {
                SdkError::TimeoutError(_) => Unreachable::Timeout,
                SdkError::DispatchFailure(e) if e.is_timeout() => Unreachable::Timeout,
                SdkError::DispatchFailure(_) => Unreachable::Unconnected,
                SdkError::ServiceError(e) if !e.raw().status().is_success() => {
                    Unreachable::Status(e.raw().status().as_u16())
                }
                SdkError::ServiceError(_) | SdkError::ResponseError(_) => Unreachable::Unreadable,
                e => {
                    // 残りの枝（client の中の誤り）は、詳しい字を記録に書き、答えには決まった字だけを出す
                    // （中の誤りの字・endpoint の URL を外に出さない。errors.rs の決まり）。
                    tracing::warn!(error = %castlist_client::error::DisplayErrorContext(&e), "cannot ask castlist");
                    Unreachable::Unreadable
                }
            })?;
        let unreadable = || Unreachable::Shape;
        let found = output
            .results()
            .iter()
            .find(|r| r.r#ref() == session_ref)
            .ok_or(Unreachable::Missing)?;
        let as_of = as_of(output.as_of()).ok_or_else(unreadable)?;
        let Some(session) = found.session() else {
            return Ok(None);
        };
        let ok = is_session_id(session.id())
            && matches!(session.kind(), "ai" | "human")
            && (1..=128).contains(&session.name().chars().count())
            && !session.name().chars().any(char::is_control);
        if !ok {
            return Err(unreadable());
        }
        Ok(Some(Answer {
            session: Session {
                id: session.id().to_owned(),
                name: session.name().to_owned(),
                kind: session.kind().to_owned(),
            },
            as_of,
        }))
    }
}

/// 答えの時刻を、残す字にする。生成した client は、答えに無い `@required` の欄を既定の値で埋める（`asOf` は 1970 年の初め）
/// ので、その時刻は無い物とする。0001〜9999 年の外も読めない物とする。
fn as_of(t: &aws_smithy_types::DateTime) -> Option<String> {
    if t.secs() == 0 && t.subsec_nanos() == 0 {
        return None;
    }
    time::OffsetDateTime::from_unix_timestamp_nanos(t.as_nanos())
        .ok()
        .filter(|t| (1..=9999).contains(&t.year()))
        .map(crate::db::stamp)
}

/// castlist のセッションの id の形（`ai.common#SessionId`: 小文字の 16 進の UUID の字）。答えに入れて返すので見る。
pub(crate) fn is_session_id(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    groups.len() == 5
        && groups.iter().zip([8, 4, 4, 4, 12]).all(|(g, len)| {
            g.len() == len && g.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
}

/// `http://<host>:<port>`（後ろの `/` は無くてよい）の `<host>:<port>`。path・利用者の名・`https://` は受けない。
fn parse_base(url: &str) -> Result<String, String> {
    let rule = || format!("http://<host>:<port> の形（{url}）");
    let addr = url
        .strip_prefix("http://")
        .map(|rest| rest.strip_suffix('/').unwrap_or(rest))
        .ok_or_else(rule)?;
    let (host, port) = addr.rsplit_once(':').ok_or_else(rule)?;
    let host_ok = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
    let port_ok =
        port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p > 0);
    if !host_ok || !port_ok {
        return Err(rule());
    }
    Ok(addr.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids_are_lowercase_uuids() {
        assert!(is_session_id("019a0000-0000-7000-8000-00000000000a"));
        for ng in [
            "",
            "019A0000-0000-7000-8000-00000000000a",
            "019a0000-0000-7000-8000-00000000000",
            "019a0000-0000-7000-8000-00000000000a-",
            "../0000-0000-7000-8000-00000000000a",
            "019a00000000-7000-8000-00000000000a",
        ] {
            assert!(!is_session_id(ng), "{ng}");
        }
    }

    #[test]
    fn a_missing_as_of_is_not_a_time() {
        assert_eq!(as_of(&aws_smithy_types::DateTime::from_secs(0)), None);
        assert_eq!(
            as_of(&aws_smithy_types::DateTime::from_secs(1_795_478_400)),
            Some("2026-11-24T00:00:00.000Z".to_owned())
        );
    }
}
