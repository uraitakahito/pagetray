//! DB のメッセージの記録の行（[`crate::db::MessageRow`]）を、定義の `Message` にする（ListMessages の行・PutMessage の答え・
//! 新着の知らせで同じ形。[`message`]・[`put_message_output`]）。送り手の欄は、ある時だけ。
use pagetray_sdk::model::{ActorSummary, Message, Sender};
use pagetray_sdk::output::PutMessageOutput;

use crate::datetime;
use crate::db::MessageRow;

/// 送り手の列（senders を left join した物）を、答えの送り手の欄にする。付随する id が無ければ無い。
/// castlist の答え（セッションと答えた時刻）は、ある時だけ。答えは `session` と古い名 `actor` の両方に載せる（4.0.0 で
/// `actor` を落とす）。
#[allow(deprecated)]
fn sender(
    issuer: Option<String>,
    r#ref: Option<String>,
    session: (Option<String>, Option<String>, Option<String>),
    resolved_at: Option<&str>,
) -> Result<Option<Sender>, String> {
    let (Some(issuer), Some(r#ref)) = (issuer, r#ref) else {
        return Ok(None);
    };
    let session = match session {
        (Some(id), Some(name), Some(kind)) => Some(ActorSummary { id, name, kind }),
        _ => None,
    };
    Ok(Some(Sender {
        issuer,
        r#ref,
        resolved_at: session.as_ref().and(resolved_at.map(datetime).transpose()?),
        actor: session.clone(),
        session,
    }))
}

/// DB のメッセージの記録の行を、答えの記録にする。直せなければ（DB の時刻が読めない）、その訳の字。
pub fn message(r: MessageRow) -> Result<Message, String> {
    let time = |t: Option<&str>| t.map(datetime).transpose();
    Ok(Message {
        sent_at: datetime(&r.sent_at)?,
        delivered_at: time(r.delivered_at.as_deref())?,
        created_at: datetime(&r.created_at)?,
        updated_at: datetime(&r.updated_at)?,
        sender: sender(
            r.actor_issuer,
            r.actor_ref,
            (r.actor_id, r.actor_name, r.actor_kind),
            r.resolved_at.as_deref(),
        )?,
        project: r.project,
        id: r.message_id,
        key: r.key,
        heading: r.heading,
        from: r.from_name,
        to: r.to_name,
        text: r.text,
        state: r.state,
        via: r.via,
        // 1 以上の数（定義が見てある）。i32 に入らない数は置けない。
        deliveries: r.deliveries.and_then(|n| i32::try_from(n).ok()),
        reply_to: r.reply_to,
    })
}

/// 置いた・書き足した答え（`status` は 201 か 200）。
pub fn put_message_output(m: Message, status: i32) -> PutMessageOutput {
    PutMessageOutput {
        project: m.project,
        id: m.id,
        key: m.key,
        heading: m.heading,
        from: m.from,
        to: m.to,
        text: m.text,
        sent_at: m.sent_at,
        state: m.state,
        delivered_at: m.delivered_at,
        via: m.via,
        deliveries: m.deliveries,
        reply_to: m.reply_to,
        created_at: m.created_at,
        updated_at: m.updated_at,
        sender: m.sender,
        status,
    }
}
