//! 送り手の新旧の名（3.1.0 から 4.0.0 まで並べる）。PutMessage の `sessionIssuer`・`sessionRef` と古い名 `actorIssuer`・`actorRef`
//! のどちらも受け、両方あって値が違えば断る。古い名で来たら、記録に決まった語 `legacy-sender-query` の warn の行を 1 行書き
//! （操作の名と出した物だけ。参照の値は書かない）、起きてからの数を足す（`/healthz` の `legacySenderQueries`。呼ぶ側に古い名が
//! 残っていないかを見るため）。artifact-shelf 1.1.0 と同じ。
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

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

/// 要求が使った名（断りの 400 の `fieldList` を、要求の名にするため）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    Session,
    Actor,
}

impl Name {
    /// 付随する id の参照の欄の path。
    pub fn ref_path(self) -> &'static str {
        match self {
            Name::Session => "/sessionRef",
            Name::Actor => "/actorRef",
        }
    }
}

/// 見終えた送り手の付随する id（出した物・参照・要求が使った名）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SenderQuery {
    pub issuer: String,
    pub r#ref: String,
    pub name: Name,
}

/// 置く要求の、送り手の付随する id の新旧の組を 1 つにする。どちらの組も片方だけは断り、両方の組があって値が違えば断る。
/// 両方が同じなら新しい名として扱う。古い名を書いていれば `legacy` に数える（断る時も）。
pub fn pair(
    operation: &str,
    legacy: &Legacy,
    session: (Option<&String>, Option<&String>),
    actor: (Option<&String>, Option<&String>),
) -> Result<Option<SenderQuery>, String> {
    if actor.0.is_some() || actor.1.is_some() {
        legacy.note(operation, actor.0.map(String::as_str));
    }
    let whole = |(issuer, r#ref): (Option<&String>, Option<&String>), name| match (issuer, r#ref) {
        (None, None) => Ok(None),
        (Some(issuer), Some(r#ref)) => Ok(Some(SenderQuery {
            issuer: issuer.clone(),
            r#ref: r#ref.clone(),
            name,
        })),
        _ => Err(text("session-pair")),
    };
    match (whole(session, Name::Session)?, whole(actor, Name::Actor)?) {
        (Some(new), Some(old)) if (&new.issuer, &new.r#ref) != (&old.issuer, &old.r#ref) => {
            Err(text("session-mismatch"))
        }
        (Some(new), _) => Ok(Some(new)),
        (None, old) => Ok(old),
    }
}
