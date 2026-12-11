//! 送り手の古い名（3.1.0 で新旧を並べ、4.0.0 で断る）。PutMessage の古い名 `actorIssuer`・`actorRef` が 1 つでもあれば、
//! 何も置かずに 400 で断る（`fieldList` は古い名。訳は新しい名 `sessionIssuer`・`sessionRef` を使うよう言う）。
//! 断る時も、記録に決まった語 `legacy-sender-query` の warn の行を 1 行書き（操作の名と出した物だけ。参照の値は書かない）、
//! 起きてからの数を足す（`/healthz` の `legacySenderQueries`。呼ぶ側に古い名が残っていないかを、断った数で見るため）。
//! artifact-shelf 2.0.0 と同じ。
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::errors::PutFailure;
use crate::i18n::text;

/// 送り手の古い名で来た要求の数（起きてから。どの handler も同じ物を使う）。
#[derive(Clone, Default)]
pub struct Legacy(Arc<AtomicU64>);

impl Legacy {
    /// 古い名で来た要求を、記録に 1 行書いて数える。
    pub fn note(&self, operation: &str, issuer: Option<&str>) {
        self.0.fetch_add(1, Ordering::Relaxed);
        tracing::warn!(
            "legacy-sender-query operation={operation} issuer={}",
            issuer.unwrap_or("-")
        );
    }

    /// 起きてからの数。
    pub fn count(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

/// 見終えた送り手の付随する id（出した物・参照）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SenderQuery {
    pub issuer: String,
    pub r#ref: String,
}

/// 置く要求の、送り手の付随する id の組を見る。古い名（`actor`）が 1 つでもあれば、数えて断る（新しい名と同じ値でも）。
/// 新しい名（`session`）は、片方だけなら断る。
pub fn pair(
    operation: &str,
    legacy: &Legacy,
    session: (Option<&String>, Option<&String>),
    actor: (Option<&String>, Option<&String>),
) -> Result<Option<SenderQuery>, PutFailure> {
    if actor.0.is_some() || actor.1.is_some() {
        legacy.note(operation, actor.0.map(String::as_str));
        let path = if actor.1.is_some() {
            "/actorRef"
        } else {
            "/actorIssuer"
        };
        return Err(PutFailure::Field(text("session-legacy"), path));
    }
    match session {
        (None, None) => Ok(None),
        (Some(issuer), Some(r#ref)) => Ok(Some(SenderQuery {
            issuer: issuer.clone(),
            r#ref: r#ref.clone(),
        })),
        _ => Err(PutFailure::Invalid(text("session-pair"))),
    }
}
