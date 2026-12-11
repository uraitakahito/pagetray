//! DB の決まりの試験: 足すだけの送り手・外のキー・接続の設定・開かない DB（移行の表の合わない DB は tests/migrations.rs）。
//! 書く接続と読む接続を直に使う。
mod common;

use std::path::Path;

use common::{App, remove_db, temp_db};
use pagetray_server::db::{Db, OpenError};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Connection, SqlitePool};

async fn fresh_pool(path: &Path) -> SqlitePool {
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(true),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn senders_refuse_update_and_delete() {
    let app = App::start().await;
    app.execute(
        "insert into senders(session_issuer, session_ref, created_at) values('tpm', 'claude.session:s-1', '2026-11-24T00:00:00.000Z')",
    )
    .await;
    for sql in [
        "update senders set session_ref = 'x' where id = 1",
        "delete from senders where id = 1",
        "insert or replace into senders select * from senders where id = 1",
        "replace into senders select * from senders where id = 1",
    ] {
        let refused = sqlx::query(sql)
            .execute(app.db.write())
            .await
            .expect_err(&format!("断らない: {sql}"));
        assert!(
            refused.to_string().contains("append-only: senders"),
            "{sql}: {refused}"
        );
    }
    assert_eq!(app.count("senders").await, 1);
}

#[tokio::test]
async fn foreign_keys_and_checks_refuse_bad_messages() {
    let app = App::start().await;
    let insert = |sender: &str, state: &str| {
        format!(
            "insert into messages(project, message_id, heading, from_name, to_name, text, sent_at, state, created_at, updated_at, sender_id)
             values('p', 'm-1', 'request', 'a', 'b', 'x', '2026-11-24T00:00:00.000Z', '{state}', '2026-11-24T00:00:00.000Z', '2026-11-24T00:00:00.000Z', {sender})"
        )
    };
    for (sql, why) in [
        (insert("99", "waiting"), "FOREIGN KEY"),
        // 状態は、決まった字だけ。
        (insert("null", "done"), "CHECK"),
    ] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
            .execute(app.db.write())
            .await
            .expect_err(&format!("断らない: {sql}"));
        assert!(refused.to_string().contains(why), "{sql}: {refused}");
    }
    assert_eq!(app.count("messages").await, 0);
}

#[tokio::test]
async fn every_connection_has_foreign_keys_wal_busy_timeout_and_recursive_triggers() {
    let app = App::start().await;
    let mut held = Vec::new();
    for _ in 0..pagetray_server::db::READS {
        held.push(app.db.read().acquire().await.expect("読む接続"));
    }
    held.push(app.db.write().acquire().await.expect("書く接続"));
    for conn in &mut held {
        let mut got = Vec::new();
        for pragma in [
            "foreign_keys",
            "recursive_triggers",
            "busy_timeout",
            "temp_store",
        ] {
            let value: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("pragma {pragma}")))
                .fetch_one(&mut **conn)
                .await
                .unwrap();
            got.push(value);
        }
        let journal: String = sqlx::query_scalar("pragma journal_mode")
            .fetch_one(&mut **conn)
            .await
            .unwrap();
        // temp_store の 2 は MEMORY。
        assert_eq!((got, journal.as_str()), (vec![1, 1, 5000, 2], "wal"));
    }
    // 読む接続は書けない。
    let refused = sqlx::query(
        "insert into senders(session_issuer, session_ref, created_at) values('a', 'b:c', 'd')",
    )
    .execute(&mut *held[0])
    .await
    .expect_err("読む接続で書けた");
    assert!(refused.to_string().contains("readonly"), "{refused}");
}

#[tokio::test]
async fn a_db_with_broken_foreign_keys_is_not_opened() {
    let path = temp_db("broken");
    let db = Db::open(&path).await.unwrap();
    db.close().await;
    // 外のキーを切った接続で、無い送り手を指すメッセージの記録を書く。
    let mut conn =
        sqlx::SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(&path))
            .await
            .unwrap();
    sqlx::query("pragma foreign_keys = off")
        .execute(&mut conn)
        .await
        .unwrap();
    sqlx::query(
        "insert into messages(project, message_id, heading, from_name, to_name, text, sent_at, state, created_at, updated_at, sender_id)
         values('p', 'm-1', 'request', 'a', 'b', 'x', '2026-11-24T00:00:00.000Z', 'waiting', '2026-11-24T00:00:00.000Z', '2026-11-24T00:00:00.000Z', 99)",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    conn.close().await.unwrap();
    let refused = Db::open(&path).await.err().expect("開いた");
    assert!(
        matches!(&refused, OpenError::ForeignKey(rows) if rows.len() == 1),
        "{refused}"
    );
    assert!(refused.to_string().contains("messages"), "{refused}");
    remove_db(&path);
}

#[tokio::test]
async fn opening_again_keeps_the_rows_and_does_not_migrate_twice() {
    let app = App::start().await;
    app.place_message("p", "m-1", "").await;
    app.db.close().await;
    let db = Db::open(&app.path).await.unwrap();
    let messages: i64 = sqlx::query_scalar("select count(*) from messages")
        .fetch_one(db.read())
        .await
        .unwrap();
    let migrations: i64 = sqlx::query_scalar("select count(*) from _sqlx_migrations")
        .fetch_one(db.read())
        .await
        .unwrap();
    // 移行は 4 つ（0001・メッセージの記録の表の 0002・ページと file の表を落とす 0003・送り手の列の名を替える 0004）。
    // 開き直しても増えない。
    assert_eq!((messages, migrations), (1, 4));
    db.close().await;
}

/// 移行の表の無い SQLite の file（空の DB）と、無い file は開く（作る）。
#[tokio::test]
async fn an_empty_db_or_a_missing_file_is_opened() {
    let path = temp_db("empty");
    let empty = fresh_pool(&path).await;
    sqlx::query("create table other(x)")
        .execute(&empty)
        .await
        .unwrap();
    empty.close().await;
    let db = Db::open(&path).await.expect("空の DB を開けない");
    db.close().await;
    remove_db(&path);
    let path = temp_db("missing");
    let db = Db::open(&path).await.expect("無い file を開けない");
    db.close().await;
    remove_db(&path);
}
