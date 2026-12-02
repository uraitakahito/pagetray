//! 画面（callboard のメッセージの一覧）が、API（GetMessageFacets）を通して読む、絞り込みの候補と件数
//! （どれも置き場の全部。絞りに関わらない）。読む接続で読む。
use sqlx::FromRow;

use crate::db::Db;

/// 絞り込みの候補 1 つ（値と件数）。
#[derive(Debug, FromRow)]
pub struct Count {
    pub value: String,
    pub count: i64,
}

/// メッセージの一覧で、今絞っている値。候補の 100 件の外でも、候補に入れる（押して外せるように）。
#[derive(Debug, Default)]
pub struct MessagePicked<'a> {
    pub to: Option<&'a str>,
    pub from: Option<&'a str>,
    pub key: Option<&'a str>,
}

/// メッセージの一覧の、絞り込みの候補と件数（どれも置き場の全部。絞りに関わらない）。
#[derive(Debug)]
pub struct MessageFacets {
    /// 状態ごとの数（値は定義の `MessageState` の字）。
    pub states: Vec<Count>,
    /// 受け手・送り手は、多い順に 100 まで。
    pub to: Vec<Count>,
    pub from: Vec<Count>,
    /// Key は、新しく送られた順に 100 まで（Key を書かずに置いた記録は数えない）。
    pub keys: Vec<Count>,
    pub projects: Vec<Count>,
}

const MESSAGE_STATES: &str = "select state as value, count(*) as count
 from messages group by state";
const MESSAGE_TO: &str = "select to_name as value, count(*) as count
 from messages group by to_name order by 2 desc, 1 limit 100";
const MESSAGE_FROM: &str = "select from_name as value, count(*) as count
 from messages group by from_name order by 2 desc, 1 limit 100";
const MESSAGE_KEYS: &str = "select key as value, count(*) as count
 from messages where key is not null group by key order by max(sent_at) desc, 1 limit 100";
const MESSAGE_PROJECTS: &str = "select project as value, count(*) as count
 from messages group by project order by 2 desc, 1";

impl Db {
    /// メッセージの一覧の、絞り込みの候補と件数（読む接続の 1 つの取引で、同じ時点の物を読む）。
    /// 今絞っている値（`picked`）が候補の 100 件に入らなければ、その値と件数を後ろに足す。
    pub async fn message_facets(
        &self,
        picked: &MessagePicked<'_>,
    ) -> Result<MessageFacets, sqlx::Error> {
        let mut tx = self.read().begin().await?;
        let counts = |sql: &'static str| sqlx::query_as::<_, Count>(sql);
        let states = counts(MESSAGE_STATES).fetch_all(&mut *tx).await?;
        let mut to = counts(MESSAGE_TO).fetch_all(&mut *tx).await?;
        let mut from = counts(MESSAGE_FROM).fetch_all(&mut *tx).await?;
        let mut keys = counts(MESSAGE_KEYS).fetch_all(&mut *tx).await?;
        let projects = counts(MESSAGE_PROJECTS).fetch_all(&mut *tx).await?;
        for (list, column, value) in [
            (&mut to, "to_name", picked.to),
            (&mut from, "from_name", picked.from),
            (&mut keys, "key", picked.key),
        ] {
            let Some(value) = value.filter(|v| !list.iter().any(|c| c.value == *v)) else {
                continue;
            };
            // 列の名は上の 3 つだけ（値は bind する）。
            let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "select count(*) from messages where {column} = ?1"
            )))
            .bind(value)
            .fetch_one(&mut *tx)
            .await?;
            list.push(Count {
                value: value.to_owned(),
                count,
            });
        }
        tx.commit().await?;
        Ok(MessageFacets {
            states,
            to,
            from,
            keys,
            projects,
        })
    }
}
