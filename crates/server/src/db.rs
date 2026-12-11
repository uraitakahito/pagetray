//! 接続・移行・SQL。SQL は動く時に組む形（`query`・`query_as`）で書く（`.sqlx/` は要らない）。
//!
//! - 書く接続は 1 本だけ。書く物が 1 列に並ぶ。
//! - 読む接続は 4 本で、読むだけ。WAL なので、書いている間も待たずに読める。
//! - 接続の決まりは、castlist の server（crates/server/src/db.rs）と同じ。
//! - メッセージの記録は、project と id で 1 行。置く・書き足すは、書く接続の 1 つの取引で、見る・書く・答えの記録を読むをする
//!   （間に別の書く物が入らない）。
//! - 2.x のページと file の表は、移行 0003 で落とした（3.0.0 で artifact-shelf に移した）。
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{FromRow, SqlitePool};
use time::OffsetDateTime;

/// 書く接続を待つ長さ。過ぎれば「混んでいる」で返す。問い合わせの時間切れ（[`crate::REQUEST_TIMEOUT`]）より短くし、
/// 混んでいる時は「混んでいる」の 503 が、時間切れの 503 より先に答える。
pub const WRITE_WAIT: Duration = Duration::from_secs(2);
/// 読む接続を待つ長さ。過ぎれば「混んでいる」で返す（時間切れより短い）。
pub const READ_WAIT: Duration = Duration::from_secs(3);
/// 読む接続の本数。
pub const READS: u32 = 4;

/// この server の移行（crates/server/migrations/）。
static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// この server の migrations の、最も新しい版。
fn newest_migration() -> i64 {
    MIGRATOR.iter().map(|m| m.version).max().unwrap_or(0)
}

/// [`Db::backup`] の失敗。
#[derive(Debug)]
pub enum BackupError {
    /// 写しを作れない（混んでいる・DB の誤り）。
    Db(sqlx::Error),
    /// 作った写しを開けない。
    Io(std::io::Error),
}

pub struct Db {
    read: SqlitePool,
    /// 書く接続は 1 本だけ。
    write: SqlitePool,
    path: PathBuf,
}

/// 足す送り手の行: 付随する id と、castlist の答え（castlist に聞かなかった時は無い）。
pub struct NewSender {
    pub issuer: String,
    pub session_ref: String,
    pub answer: Option<crate::castlist::Answer>,
}

/// 置く・書き足すメッセージの記録の中身（形は定義と handler が見てある。時刻は [`stamp`] の字）。
pub struct NewMessage<'a> {
    pub project: &'a str,
    /// メッセージの id（呼ぶ側が付ける）。
    pub id: &'a str,
    pub key: Option<&'a str>,
    pub heading: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub text: &'a str,
    pub sent_at: &'a str,
    pub state: &'a str,
    pub delivered_at: Option<&'a str>,
    pub via: Option<&'a str>,
    pub deliveries: Option<i64>,
    pub reply_to: Option<&'a str>,
    /// 送り手（「送った側」の書き込みの物だけを渡す）。記録の送り手がまだ空なら、senders に 1 行足して記録から指す（同じ取引）。
    pub sender: Option<&'a NewSender>,
}

/// メッセージの記録の行（送り手の列は senders を left join した物）。
#[derive(Clone, Debug, FromRow)]
pub struct MessageRow {
    /// 行の番号（頁の続きの印に使う）。
    pub id: i64,
    pub project: String,
    /// メッセージの id（呼ぶ側が付けた物）。
    pub message_id: String,
    pub key: Option<String>,
    pub heading: String,
    pub from_name: String,
    pub to_name: String,
    pub text: String,
    pub sent_at: String,
    pub state: String,
    pub delivered_at: Option<String>,
    pub via: Option<String>,
    pub deliveries: Option<i64>,
    pub reply_to: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub session_issuer: Option<String>,
    pub session_ref: Option<String>,
    pub session_id: Option<String>,
    pub session_name: Option<String>,
    pub session_kind: Option<String>,
    pub resolved_at: Option<String>,
}

/// [`MessageRow`] を読む select（`messages m` と `senders s`。後ろに where を繋ぐ）。
pub const MESSAGE_ROW: &str = "select m.id, m.project, m.message_id, m.key, m.heading, m.from_name, m.to_name, m.text,
        m.sent_at, m.state, m.delivered_at, m.via, m.deliveries, m.reply_to, m.created_at, m.updated_at,
        s.session_issuer, s.session_ref, s.session_id, s.session_name, s.session_kind, s.resolved_at
 from messages m left join senders s on s.id = m.sender_id";

/// メッセージの状態の強さ。書き足しは、今より強い状態の時だけ替える（状態は前へだけ進む）:
/// `waiting`・`carried`（送った側が書く。0）＜ `expired`・`undeliverable`（1）＜ `delivered`（2）。
pub fn message_rank(state: &str) -> u8 {
    match state {
        "delivered" => 2,
        "expired" | "undeliverable" => 1,
        _ => 0,
    }
}

/// 「送った側」の書き込みか（状態が `waiting` か `carried`）。送り手を castlist に聞いて残すのは、この書き込みだけ。
pub fn message_from_sender(state: &str) -> bool {
    matches!(state, "waiting" | "carried")
}

/// 書けない訳。
#[derive(Debug)]
pub enum WriteError {
    /// 書く接続が空かない（混んでいる）。
    Busy,
    /// 一意の決まりに当たった（同じ project と id の記録を、同じ時に置いた）。
    Taken,
    Db(sqlx::Error),
}

impl From<sqlx::Error> for WriteError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::PoolTimedOut => WriteError::Busy,
            e if e
                .as_database_error()
                .is_some_and(|d| d.is_unique_violation()) =>
            {
                WriteError::Taken
            }
            e => WriteError::Db(e),
        }
    }
}

/// DB を開けない訳。
#[derive(Debug)]
pub enum OpenError {
    Db(sqlx::Error),
    /// 移行に落ちた。sqlx は、当てた移行の表を、当てる前にこの server の migrations と突き合わせる（合わなければ 1 つも当てない）。
    Migrate(sqlx::migrate::MigrateError),
    /// 外のキーの崩れた行がある（表と rowid と、指す先の表）。
    ForeignKey(Vec<String>),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Db(e) => write!(f, "DB を開けない: {e}"),
            // 無い版がこの server の最も新しい版より後なら、後の版（移行を足した版）が書いた DB（後の版から戻した時など）。
            OpenError::Migrate(MigrateError::VersionMissing(v)) if *v > newest_migration() => {
                write!(
                    f,
                    "この server より新しい版の DB（この server の migrations に無い移行 {v} を当ててある）。\
                 開かずに止める。書いた版の image で起こす"
                )
            }
            OpenError::Migrate(e) => write!(f, "DB の移行に落ちた: {e}"),
            OpenError::ForeignKey(rows) => write!(
                f,
                "外のキーの崩れた行があるので開かない: {}",
                rows.join("・")
            ),
        }
    }
}

impl std::error::Error for OpenError {}

// --- 時刻 ---

/// pagetray の残す時刻の字（UTC・ミリ秒まで・いつも 24 字なので、字の順が時刻の順になる）。
pub fn stamp(t: OffsetDateTime) -> String {
    let t = t.to_offset(time::UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.year().clamp(0, 9999),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.millisecond()
    )
}

/// いまの時刻（[`stamp`] の字）。
pub fn now() -> String {
    stamp(OffsetDateTime::now_utc())
}

/// 送り手の行を 1 つ足し、その id を返す（足すだけ。置くたびに 1 行で、まとめない）。メッセージの記録と同じ取引の中で呼ぶ。
async fn add_sender(tx: &mut SqliteConnection, sender: &NewSender) -> Result<i64, sqlx::Error> {
    let answer = sender.answer.as_ref();
    sqlx::query_scalar(
        "insert into senders(session_issuer, session_ref, session_id, session_name, session_kind, resolved_at, created_at)
         values(?1, ?2, ?3, ?4, ?5, ?6, ?7)
         returning id",
    )
    .bind(&sender.issuer)
    .bind(&sender.session_ref)
    .bind(answer.map(|a| a.session.id.as_str()))
    .bind(answer.map(|a| a.session.name.as_str()))
    .bind(answer.map(|a| a.session.kind.as_str()))
    .bind(answer.map(|a| a.as_of.as_str()))
    .bind(now())
    .fetch_one(tx)
    .await
}

// --- 開く ---

impl Db {
    /// 開き、移行し、外のキーの崩れが無いかを見る。崩れがあれば開かない。
    /// 後の版（移行を足した版）が書いた DB は、移行を当てずに断る（WAL で開くので、-wal と -shm は作る）。
    pub async fn open(path: &Path) -> Result<Self, OpenError> {
        // どの接続にも: 外のキーを効かせ、置き換え（REPLACE）が行を消す時も trigger を動かす。
        // 一時の物は memory に置く（動かす image には /tmp が無い）。
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5))
            .pragma("recursive_triggers", "ON")
            .pragma("temp_store", "MEMORY");
        let write = SqlitePoolOptions::new()
            .max_connections(1)
            .acquire_timeout(WRITE_WAIT)
            .connect_with(options.clone())
            .await
            .map_err(OpenError::Db)?;
        MIGRATOR.run(&write).await.map_err(OpenError::Migrate)?;
        let broken: Vec<(String, Option<i64>, String)> =
            sqlx::query_as("select \"table\", rowid, parent from pragma_foreign_key_check")
                .fetch_all(&write)
                .await
                .map_err(OpenError::Db)?;
        if !broken.is_empty() {
            write.close().await;
            return Err(OpenError::ForeignKey(
                broken
                    .into_iter()
                    .map(|(table, rowid, parent)| {
                        let rowid = rowid.map_or("-".to_owned(), |r| r.to_string());
                        format!("{table} の rowid {rowid}（{parent} を指す）")
                    })
                    .collect(),
            ));
        }
        let read = SqlitePoolOptions::new()
            .max_connections(READS)
            .acquire_timeout(READ_WAIT)
            .connect_with(options.read_only(true))
            .await
            .map_err(OpenError::Db)?;
        Ok(Self {
            read,
            write,
            path: path.to_owned(),
        })
    }

    /// 読む接続（[`READS`] 本・読むだけ）。
    pub fn read(&self) -> &SqlitePool {
        &self.read
    }

    /// 書く接続（1 本だけ）。
    pub fn write(&self) -> &SqlitePool {
        &self.write
    }

    /// DB の file。
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn close(&self) {
        self.read.close().await;
        self.write.close().await;
    }

    /// 揃ったバックアップを、DB の隣の一時の file（`<DB>.backup-<pid>-<番号>`）に `VACUUM INTO` で作って開き、名を消してから
    /// 開いた file を返す（開いた後は名が要らず、消しても読み終えるまで中身は残る）。
    /// 読む接続で作る（0.8.x の server は書く接続。書く物を、写しを作る間ずっと待たせない）。
    /// 作る・開く・名を消すは、別の task でする。呼んだ側が待つのをやめても（守りの層の時間切れ・client が切った）、
    /// 終わりまで走って名を消すので、一時の file が DB の隣に残らない。
    pub async fn backup(&self) -> Result<std::fs::File, BackupError> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let mut name = self.path.clone().into_os_string();
        name.push(format!(
            ".backup-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let out = PathBuf::from(name);
        let read = self.read.clone();
        let task = tokio::spawn(async move {
            // VACUUM INTO は、在る file には書かない。
            let _ = tokio::fs::remove_file(&out).await;
            let made = sqlx::query("vacuum into ?1")
                .bind(out.to_string_lossy().into_owned())
                .execute(&read)
                .await;
            if let Err(e) = made {
                // 途中まで書いた file が残っていれば消す。
                let _ = tokio::fs::remove_file(&out).await;
                return Err(BackupError::Db(e));
            }
            let file = std::fs::File::open(&out);
            let _ = tokio::fs::remove_file(&out).await;
            file.map_err(BackupError::Io)
        });
        task.await
            .map_err(|e| BackupError::Io(std::io::Error::other(e)))?
    }

    /// メッセージの記録を 1 件置く・書き足す（1 つの transaction）。置いた（true）か書き足した（false）かと、書いた後の記録を返す。
    /// 書き足しは、届く順に依らない（「渡した」の記録が「送った」の記録より先に届いても、同じ記録になる）:
    /// - 初めての project と id なら置く（状態は来たまま。送り手があれば、senders に 1 行足して指す）。
    /// - もうあれば書き足す: 状態は前へだけ進む（[`message_rank`] が今より強い時だけ替える）。渡した回数は大きい方を保つ。
    ///   渡した時は、状態を替えた時か、今が空の時だけ入れる。届いた時刻は、まだ無い時だけ入れる（初めの時刻を保つ）。
    ///   送り手は、まだ空の時だけ入れる（呼ぶ側は、「送った側」の書き込みの送り手だけを渡す）。ほかの欄は、初めに置いた値を保つ。
    pub async fn put_message(
        &self,
        message: &NewMessage<'_>,
    ) -> Result<(bool, MessageRow), WriteError> {
        let mut tx = self.write.begin().await?;
        let now = now();
        let existing: Option<(i64, String, Option<i64>)> = sqlx::query_as(
            "select id, state, sender_id from messages where project = ?1 and message_id = ?2",
        )
        .bind(message.project)
        .bind(message.id)
        .fetch_optional(&mut *tx)
        .await?;
        let created = existing.is_none();
        let id = match existing {
            Some((id, state, sender_id)) => {
                let advance = message_rank(message.state) > message_rank(&state);
                // 送り手の行を足すのは、記録の送り手がまだ空の時だけ（足すだけの表に、指されない行を残さない）。
                let sender_id = match (sender_id, message.sender) {
                    (None, Some(sender)) => Some(add_sender(&mut tx, sender).await?),
                    _ => None,
                };
                sqlx::query(
                    "update messages
                     set state = case when ?2 then ?3 else state end,
                         via = case when ?4 is not null and (?2 or via is null) then ?4 else via end,
                         deliveries = case when ?5 is null then deliveries
                                           when deliveries is null then ?5
                                           else max(deliveries, ?5) end,
                         delivered_at = coalesce(delivered_at, ?6),
                         sender_id = coalesce(sender_id, ?7),
                         updated_at = ?8
                     where id = ?1",
                )
                .bind(id)
                .bind(advance)
                .bind(message.state)
                .bind(message.via)
                .bind(message.deliveries)
                .bind(message.delivered_at)
                .bind(sender_id)
                .bind(&now)
                .execute(&mut *tx)
                .await?;
                id
            }
            None => {
                let sender_id = match message.sender {
                    Some(sender) => Some(add_sender(&mut tx, sender).await?),
                    None => None,
                };
                sqlx::query_scalar(
                    "insert into messages(project, message_id, key, heading, from_name, to_name, text, sent_at, state,
                                          delivered_at, via, deliveries, reply_to, created_at, updated_at, sender_id)
                     values(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14, ?15)
                     returning id",
                )
                .bind(message.project)
                .bind(message.id)
                .bind(message.key)
                .bind(message.heading)
                .bind(message.from)
                .bind(message.to)
                .bind(message.text)
                .bind(message.sent_at)
                .bind(message.state)
                .bind(message.delivered_at)
                .bind(message.via)
                .bind(message.deliveries)
                .bind(message.reply_to)
                .bind(&now)
                .bind(sender_id)
                .fetch_one(&mut *tx)
                .await?
            }
        };
        let row = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{MESSAGE_ROW} where m.id = ?1"
        )))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok((created, row))
    }
}

#[cfg(test)]
mod tests {
    use super::stamp;
    use time::OffsetDateTime;
    use time::format_description::well_known::Rfc3339;

    #[test]
    fn stamp_is_utc_with_milliseconds_and_24_chars() {
        let t = OffsetDateTime::parse("2026-11-24T09:00:00.123456+09:00", &Rfc3339).unwrap();
        assert_eq!(stamp(t), "2026-11-24T00:00:00.123Z");
        let t = OffsetDateTime::parse("2026-11-24T00:00:05Z", &Rfc3339).unwrap();
        assert_eq!(stamp(t), "2026-11-24T00:00:05.000Z");
    }
}
