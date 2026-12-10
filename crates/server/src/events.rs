//! 新着の知らせ（SSE。`GET /api/events`。手の道）。メッセージの記録を置く・書き足すたび（替わらなかった時も）に、その記録を
//! 1 件送る。
//!
//! - 中身は、API の答えと同じ camelCase の記録（`ai.pagetray#Message`）。
//! - event の名は `message-record`（`message` にはしない。EventSource の既定の event の型と同じ名で、名の無い event と
//!   同じ受け手に届くため）。2.x にあったページ・file・返事・印の知らせ（名の無い event・`file`・`reply`・`review`）は、
//!   3.0.0 で artifact-shelf に移した。
//! - 聞いている者が無くても失敗にしない。遅れて取りこぼした聞き手は、捨てた分を飛ばして続ける（[`CAPACITY`] 件を覚える。
//!   聞き手は、一覧を読み直せば出る）。keep-alive は axum の既定（15 秒ごとの注釈の行）。
//! - 止める合図を受けたら（[`Events::new`] の印）、どの流れも閉じる。閉じないと、止める時に走っている物を終えるのを待つ所
//!   （src/main.rs）が、聞き手が切るまで待ち続ける。
use std::convert::Infallible;

use aws_smithy_types::DateTime;
use aws_smithy_types::date_time::Format;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use pagetray_sdk::model::{Message, Sender};
use serde_json::{Map, Value, json};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};
use tokio_util::sync::CancellationToken;

/// 聞き手ごとに覚えておく知らせの数。
pub const CAPACITY: usize = 64;

/// event の名。
const NAME: &str = "message-record";

/// 知らせを送る所（どの handler も同じ物を使う。複製しても同じ channel）。
#[derive(Clone)]
pub struct Events {
    sender: broadcast::Sender<String>,
    /// 止める合図を受けた印。付いたら、どの流れも閉じる。
    closing: CancellationToken,
}

impl Events {
    /// `closing` が付いたら、どの流れも閉じる。
    pub fn new(closing: CancellationToken) -> Self {
        Self {
            sender: broadcast::channel(CAPACITY).0,
            closing,
        }
    }

    /// メッセージの記録を知らせる。聞き手が無くても失敗にしない。記録を JSON にできなければ（時刻が答えに書けない）、
    /// 記録に書いて送らない。
    pub fn send(&self, message: &Message) {
        // 記録に書く名は `<project>/<id>`。
        let path = format!("{}/{}", message.project, message.id);
        match message_json(message) {
            Ok(data) => {
                let listeners = self.sender.send(data.to_string()).unwrap_or(0);
                tracing::debug!(event = NAME, path = %path, listeners, "event sent");
            }
            Err(e) => tracing::warn!(path = %path, "cannot send the event: {e}"),
        }
    }
}

/// `GET /api/events`。聞き始めた後の知らせを、1 件ずつ流す。
pub async fn stream(
    State(events): State<Events>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    // 遅れて取りこぼした分（Lagged）は捨てて続ける。止める合図を受けたら閉じる。
    let stream = BroadcastStream::new(events.sender.subscribe())
        .filter_map(Result::ok)
        .map(|data| Ok(Event::default().event(NAME).data(data)));
    // tokio-stream の StreamExt には take_until が無いので、futures-util の物を名指して呼ぶ（名が重なるため）。
    let stream = futures_util::StreamExt::take_until(stream, events.closing.cancelled_owned());
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// 答えの時刻の字（生成した層の答えと同じ `date-time` の形）。
fn time(t: &DateTime) -> Result<String, String> {
    t.fmt(Format::DateTime)
        .map_err(|e| format!("cannot format the time: {e}"))
}

/// いつもある欄。
fn fields<const N: usize>(pairs: [(&str, Value); N]) -> Map<String, Value> {
    pairs
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

/// 値のある時だけ、欄を足す。
fn put(object: &mut Map<String, Value>, name: &str, value: Option<Value>) {
    if let Some(value) = value {
        object.insert(name.to_owned(), value);
    }
}

/// 送り手の欄（生成した層の `Sender` の答えと同じ形）。
fn sender_json(sender: &Sender) -> Result<Value, String> {
    let mut object = fields([
        ("issuer", json!(sender.issuer)),
        ("ref", json!(sender.r#ref)),
    ]);
    let session = sender
        .session
        .as_ref()
        .map(|a| json!({ "id": a.id, "name": a.name, "kind": a.kind }));
    // 古い名 `actor` にも同じ物を載せる（4.0.0 で落とす）。
    put(&mut object, "actor", session.clone());
    put(&mut object, "session", session);
    put(
        &mut object,
        "resolvedAt",
        sender
            .resolved_at
            .as_ref()
            .map(time)
            .transpose()?
            .map(Value::from),
    );
    Ok(Value::Object(object))
}

/// メッセージの記録の JSON（生成した層の `Message` の答えと同じ欄と字。ListMessages の行と同じ）。
fn message_json(message: &Message) -> Result<Value, String> {
    let at = |t: Option<&DateTime>| t.map(time).transpose().map(|t| t.map(Value::from));
    let mut object = fields([
        ("project", json!(message.project)),
        ("id", json!(message.id)),
        ("heading", json!(message.heading)),
        ("from", json!(message.from)),
        ("to", json!(message.to)),
        ("text", json!(message.text)),
        ("sentAt", json!(time(&message.sent_at)?)),
        ("state", json!(message.state)),
        ("createdAt", json!(time(&message.created_at)?)),
        ("updatedAt", json!(time(&message.updated_at)?)),
    ]);
    put(&mut object, "key", message.key.clone().map(Value::from));
    put(
        &mut object,
        "deliveredAt",
        at(message.delivered_at.as_ref())?,
    );
    put(&mut object, "via", message.via.clone().map(Value::from));
    put(
        &mut object,
        "deliveries",
        message.deliveries.map(Value::from),
    );
    put(
        &mut object,
        "replyTo",
        message.reply_to.clone().map(Value::from),
    );
    put(
        &mut object,
        "sender",
        message.sender.as_ref().map(sender_json).transpose()?,
    );
    Ok(Value::Object(object))
}
