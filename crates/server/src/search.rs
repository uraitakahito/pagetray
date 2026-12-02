//! メッセージの記録を探す（ListMessages）の DB の所。読む接続の 1 つの取引の中で、1 頁を読む。
//!
//! - 頁は、送った時刻（`sent_at`）と行の id の組で続ける（keyset）。同じ時刻の行が頁の境に並んでも、抜けず重ならない。
//! - q は本文と送り手・受け手の名の部分一致。
//! - SQL は書いた条件の欠片だけを繋ぎ、値は bind するだけ（[`message_plans`] の試験が、索引で引くことを見る）。
use sqlx::{QueryBuilder, Sqlite};

use crate::db::{Db, MESSAGE_ROW, MessageRow};

/// 1 頁の既定。
pub const LIMIT: i64 = 100;

/// メッセージの記録を探す条件（どれも AND）。形は定義と handler が見てある。
#[derive(Clone, Debug, Default)]
pub struct MessageQuery {
    pub project: Option<String>,
    pub key: Option<String>,
    /// 受け手の名（同じ値の物）。
    pub to: Option<String>,
    /// 送り手の名（同じ値の物）。
    pub from: Option<String>,
    pub state: Option<String>,
    pub heading: Option<String>,
    /// 本文と送り手・受け手の名に含まれる字（前後の空白を落とし、空なら絞らない。大小を分ける）。
    pub q: Option<String>,
    /// 古い順（無ければ新しい順）。
    pub oldest: bool,
    /// 前の頁の最後の行の、送った時刻と id。
    pub after: Option<(String, i64)>,
    pub limit: i64,
}

/// 1 頁と、次の頁があるか。
pub struct Page<T> {
    pub rows: Vec<T>,
    pub more: bool,
}

/// 並べ方と頁の続き（時刻の列 `column` と id の組の keyset）と、1 つ多く読む limit を足す。
fn order_by(
    q: &mut QueryBuilder<Sqlite>,
    table: &str,
    column: &str,
    oldest: bool,
    after: Option<&(String, i64)>,
    limit: i64,
) {
    let (cmp, dir) = if oldest { (">", "asc") } else { ("<", "desc") };
    if let Some((at, id)) = after {
        q.push(format!(" and ({table}.{column}, {table}.id) {cmp} ("))
            .push_bind(at.clone())
            .push(", ")
            .push_bind(*id)
            .push(")");
    }
    // 次の頁があるかを見るため、1 つ多く読む。
    q.push(format!(
        " order by {table}.{column} {dir}, {table}.id {dir} limit "
    ))
    .push_bind(limit + 1);
}

/// 1 頁より 1 つ多く読んだ行を、1 頁と次の頁があるかに分ける。
fn page<T>(mut rows: Vec<T>, limit: i64) -> Page<T> {
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let more = rows.len() > limit;
    rows.truncate(limit);
    Page { rows, more }
}

impl MessageQuery {
    fn builder(&self) -> QueryBuilder<Sqlite> {
        let mut q = QueryBuilder::new(MESSAGE_ROW);
        q.push(" where 1");
        for (column, value) in [
            ("project", &self.project),
            ("key", &self.key),
            ("to_name", &self.to),
            ("from_name", &self.from),
            ("state", &self.state),
            ("heading", &self.heading),
        ] {
            if let Some(value) = value {
                q.push(format!(" and m.{column} = "))
                    .push_bind(value.clone());
            }
        }
        if let Some(text) = self.q.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            q.push(" and (instr(m.text, ")
                .push_bind(text.to_owned())
                .push(") > 0 or instr(m.from_name, ")
                .push_bind(text.to_owned())
                .push(") > 0 or instr(m.to_name, ")
                .push_bind(text.to_owned())
                .push(") > 0)");
        }
        order_by(
            &mut q,
            "m",
            "sent_at",
            self.oldest,
            self.after.as_ref(),
            self.limit,
        );
        q
    }
}

impl Db {
    /// 条件に合うメッセージの記録の 1 頁（読む接続の 1 つの取引の中で読む）。
    pub async fn list_messages(
        &self,
        query: &MessageQuery,
    ) -> Result<Page<MessageRow>, sqlx::Error> {
        let mut tx = self.read().begin().await?;
        let rows: Vec<MessageRow> = query.builder().build_query_as().fetch_all(&mut *tx).await?;
        tx.commit().await?;
        Ok(page(rows, query.limit))
    }
}

/// メッセージの記録を探す SQL（名と SQL）。試験が `explain query plan` で、messages を索引なしに端から読まないかを見る。
pub fn message_plans() -> Vec<(&'static str, String)> {
    fn x() -> Option<String> {
        Some("x".to_owned())
    }
    fn after() -> Option<(String, i64)> {
        Some(("2026-11-24T00:00:00.000Z".to_owned(), 1))
    }
    let sql = |f: fn(&mut MessageQuery)| {
        let mut q = MessageQuery {
            limit: LIMIT,
            ..MessageQuery::default()
        };
        f(&mut q);
        q.builder().into_string()
    };
    vec![
        ("plain", sql(|_| {})),
        ("oldest", sql(|q| q.oldest = true)),
        ("project", sql(|q| q.project = x())),
        ("key", sql(|q| q.key = x())),
        ("to", sql(|q| q.to = x())),
        ("from", sql(|q| q.from = x())),
        ("state", sql(|q| q.state = x())),
        ("heading", sql(|q| q.heading = x())),
        ("q", sql(|q| q.q = x())),
        ("after", sql(|q| q.after = after())),
        (
            "after_oldest",
            sql(|q| (q.oldest, q.after) = (true, after())),
        ),
        (
            "all",
            sql(|q| {
                q.project = x();
                q.key = x();
                q.to = x();
                q.from = x();
                q.state = x();
                q.heading = x();
                q.q = x();
                q.after = after();
            }),
        ),
    ]
}
