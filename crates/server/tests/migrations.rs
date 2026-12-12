//! 移行の file と、移行の表の合わない DB。出した移行の file は 1 byte も替えない。後の版が書いた DB は、移行を当てずに断る。
mod common;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use common::{remove_db, temp_db};
use pagetray_server::db::{Db, OpenError};
use sha2::{Digest, Sha256, Sha384};
use sqlx::migrate::MigrateError;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

/// 出した版（1.0.0 から）が当てた移行の file と、その SHA-256。1 byte も替えない（替えると checksum が変わり、動いている DB を
/// sqlx の移行が「中身の違う移行」として断る）。直す時は新しい番号の file を足す。
/// 値は `git show <出した版の tag>:crates/server/migrations/<file> | shasum -a 256`（0001 は v1.0.0、0002 は v1.1.0、0003 は v3.0.0、0004 は v4.0.0）。
const RELEASED: [(&str, &str); 4] = [
    (
        "0001_init.sql",
        "c70cb75ceb0c5da65701fcf6df1cf036dff939ad5c6a040d033ae3320fb7451e",
    ),
    (
        "0002_messages.sql",
        "556248f65bd458e516642a6c8883f37d7aac9f34cc60bb2c1b71cf3826d34683",
    ),
    (
        "0003_drop_artifacts.sql",
        "283b2b9c4379a861fe3f0979b96cd417e8bc071602cac62f2a6015122801a0b2",
    ),
    (
        "0004_rename_session.sql",
        "cc8d194e2d305f438d650f5ef7e066d6cd1523cce3a4494f57ff2aa4d954364f",
    ),
];
/// 足したが、まだ出していない移行の file。出したら [`RELEASED`] に移す。
const UNRELEASED: [&str; 0] = [];

fn migrations_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

async fn sha256(path: &Path) -> String {
    hex(&Sha256::digest(tokio::fs::read(path).await.unwrap()))
}

/// folder の中の file の名。
async fn names(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut entries = tokio::fs::read_dir(dir).await.unwrap();
    while let Some(entry) = entries.next_entry().await.unwrap() {
        found.push(entry.file_name().to_string_lossy().into_owned());
    }
    found.sort();
    found
}

/// この server の移行の file の checksum（sqlx の SHA-384）の 16 進。
async fn checksum(file: &str) -> String {
    hex(&Sha384::digest(
        tokio::fs::read(migrations_dir().join(file)).await.unwrap(),
    ))
}

/// この server の `0001_init.sql` の checksum。
async fn ours() -> String {
    checksum("0001_init.sql").await
}

/// 出した版が書いた DB の形を作る: 出した移行の file（[`RELEASED`]）の初めの `upto` 個を当て、当てた印を移行の表に書く
/// （sqlx が当てた時と同じ版と checksum）。`rows` の SQL で行を置いてから閉じる。
async fn released_db(tag: &str, upto: usize, rows: &[&str]) -> PathBuf {
    let path = temp_db(tag);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .expect("DB を作る");
    sqlx::query(
        "create table _sqlx_migrations (version bigint primary key, description text not null, \
         installed_on timestamp not null default current_timestamp, success boolean not null, \
         checksum blob not null, execution_time bigint not null)",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (i, (file, _)) in RELEASED.iter().take(upto).enumerate() {
        let sql = tokio::fs::read_to_string(migrations_dir().join(file))
            .await
            .unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        let (version, description) = file.trim_end_matches(".sql").split_once('_').unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "insert into _sqlx_migrations (version, description, success, checksum, execution_time) \
             values ({}, '{description}', true, x'{}', 1)",
            version.parse::<i64>().unwrap(),
            checksum(file).await,
        )))
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(i + 1, version.parse::<usize>().unwrap(), "{file}");
    }
    for sql in rows {
        sqlx::query(sqlx::AssertSqlSafe((*sql).to_owned()))
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    pool.close().await;
    path
}

/// 読むだけの接続で、1 つの値を読む。
async fn read_scalar<T>(path: &Path, sql: &str) -> T
where
    T: for<'r> sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite> + Send + Unpin,
{
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::new().filename(path).read_only(true))
        .await
        .unwrap();
    let value = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(&pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
    pool.close().await;
    value
}

/// 2.x の DB にあって、0003 で落とす表。
const DROPPED: [&str; 6] = [
    "files",
    "files_removed",
    "page_targets",
    "pages",
    "pages_fts",
    "removed",
];

/// 移行の表の行（版・名・checksum の 16 進）と表を 1 つ持つ DB を作る。
async fn ledger_db(tag: &str, rows: &[(i64, &str, String)]) -> PathBuf {
    let path = temp_db(tag);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true),
        )
        .await
        .expect("DB を作る");
    sqlx::query(
        "create table _sqlx_migrations (version bigint primary key, description text not null, \
         installed_on timestamp not null default current_timestamp, success boolean not null, \
         checksum blob not null, execution_time bigint not null)",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (version, description, checksum) in rows {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "insert into _sqlx_migrations (version, description, success, checksum, execution_time) \
             values ({version}, '{description}', true, x'{checksum}', 1)"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    for sql in [
        "create table pages (id integer primary key, project text not null, body blob not null)",
        "insert into pages (id, project, body) values (1, 'ai', x'00')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    pool.close().await;
    path
}

/// DB の表の名と、移行の表の版。
async fn contents(path: &Path) -> (Vec<String>, Vec<i64>) {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::new().filename(path))
        .await
        .expect("DB を開く");
    let tables =
        sqlx::query_scalar("select name from sqlite_master where type = 'table' order by name")
            .fetch_all(&pool)
            .await
            .unwrap();
    let versions = sqlx::query_scalar("select version from _sqlx_migrations order by version")
        .fetch_all(&pool)
        .await
        .unwrap();
    pool.close().await;
    (tables, versions)
}

/// 出した移行の file は 1 byte も替えず、migrations/ には、出した物と、まだ出していないと名指した物のほかを置かない
/// （次の file を足した時に、ここに足し忘れると落ちる）。
#[tokio::test]
async fn released_migrations_stay_byte_for_byte() {
    for (file, want) in RELEASED {
        assert_eq!(sha256(&migrations_dir().join(file)).await, want, "{file}");
    }
    for file in names(&migrations_dir()).await {
        assert!(
            RELEASED.iter().any(|(f, _)| *f == file) || UNRELEASED.contains(&file.as_str()),
            "{file}: tests/migrations.rs の RELEASED か UNRELEASED に足す"
        );
    }
}

/// 1.0.x の DB（移行は 0001 だけ）は、開く時に 0002（メッセージの記録の表）・0003（ページと file の表を落とす）・
/// 0004（送り手の列の名をセッションに）を当てる。
#[tokio::test]
async fn a_database_from_1_0_gets_the_messages_table_and_loses_the_page_tables() {
    let path = released_db(
        "upgrade-1-0",
        1,
        &["insert into pages(project, key, kind, n, title, role, workspace, created_at, body)
           values('p', 'K-1', 'plan', 1, '計画', 'tpm', '', '2026-11-24T00:00:00.000Z', x'3c703e783c2f703e')"],
    )
    .await;
    let (tables, versions) = contents(&path).await;
    assert!(!tables.contains(&"messages".to_owned()), "{tables:?}");
    assert_eq!(versions, [1]);

    let db = Db::open(&path).await.expect("1.0.x の DB を開く");
    db.close().await;
    let (tables, versions) = contents(&path).await;
    assert!(tables.contains(&"messages".to_owned()), "{tables:?}");
    assert!(tables.contains(&"senders".to_owned()), "{tables:?}");
    for table in DROPPED {
        assert!(!tables.contains(&table.to_owned()), "{table}: {tables:?}");
    }
    assert_eq!(versions, [1, 2, 3, 4]);
    remove_db(&path);
}

/// pagetray 2.1.x の DB（移行は 0001 と 0002）に、ページ・file・見た物・消した番号・メッセージの記録・送り手の行があっても、
/// 開く時に 0003 を当てて、ページと file の表（[`DROPPED`]）と索引を落とす（続けて 0004 も当てる）。メッセージの記録と送り手（ページや file だけが
/// 指していた行も）は、そのまま残る。外のキーも崩れない。
#[tokio::test]
async fn a_database_from_2_1_drops_pages_and_files_and_keeps_messages_and_senders() {
    let at = "'2026-11-24T00:00:00.000Z'";
    let path = released_db(
        "upgrade-2-1",
        2,
        &[
            &format!(
                "insert into senders(actor_issuer, actor_ref, actor_id, actor_name, actor_kind, resolved_at, created_at)
                 values('tpm', 'claude.session:a', 'id-a', 't-1.swe.1', 'ai', {at}, {at}),
                       ('tpm', 'claude.session:b', null, null, null, null, {at}),
                       ('tpm', 'claude.session:c', null, null, null, null, {at})"
            ),
            &format!(
                "insert into pages(project, key, kind, n, title, role, workspace, created_at, body, sender_id, asked_at, verdict)
                 values('p', 'K-1', 'plan', 1, '計画', 'tpm', '', {at}, x'00', 1, {at}, null),
                       ('p', 'K-1', 'review', 1, 'レビュー', 'staff-engineer', '', {at}, x'00', null, null, 'approve')"
            ),
            "insert into pages_fts(rowid, title, text) values(1, '計画', '本文'), (2, 'レビュー', '本文')",
            "insert into page_targets(page_id, target) values(2, '/p/K-1/plan-1.html')",
            &format!("insert into removed(project, key, kind, n, removed_at) values('p', 'K-1', 'plan', 2, {at})"),
            &format!(
                "insert into files(project, key, name, ext, n, type, size, sha256, role, workspace, created_at, body, sender_id)
                 values('p', 'K-1', 'shot', 'png', 1, 'image/png', 1, 'x', 'tpm', '', {at}, x'00', 2)"
            ),
            &format!(
                "insert into files_removed(project, key, name, ext, n, removed_at) values('p', 'K-1', 'shot', 'png', 2, {at})"
            ),
            &format!(
                "insert into messages(project, message_id, key, heading, from_name, to_name, text, sent_at, state,
                                      created_at, updated_at, sender_id)
                 values('ai', 'm-1', 'K-1', 'request', 't-1.swe.1', 'tpm', '本文', {at}, 'waiting', {at}, {at}, 3),
                       ('ai', 'm-2', null, 'reply', 'tpm', 't-1.swe.1', '返事', {at}, 'delivered', {at}, {at}, null)"
            ),
        ],
    )
    .await;
    let (tables, versions) = contents(&path).await;
    for table in DROPPED {
        assert!(tables.contains(&table.to_owned()), "{table}: {tables:?}");
    }
    assert_eq!(versions, [1, 2]);

    let db = Db::open(&path).await.expect("2.1.x の DB を開く");
    db.close().await;
    let (tables, versions) = contents(&path).await;
    for table in DROPPED {
        assert!(!tables.contains(&table.to_owned()), "{table}: {tables:?}");
    }
    assert_eq!(versions, [1, 2, 3, 4]);
    // 落とした表の索引も残らない。残る索引は、送り手とメッセージの記録の物だけ。
    let indexes: String = read_scalar(
        &path,
        "select group_concat(name, ',' order by name) from sqlite_master
         where type = 'index' and name not like 'sqlite_autoindex_%'",
    )
    .await;
    assert_eq!(indexes, "messages_sent,senders_session");
    // メッセージの記録と送り手（ページと file だけが指していた行も）は、そのまま。
    let messages: String = read_scalar(
        &path,
        "select group_concat(message_id || ':' || state || ':' || coalesce(sender_id, '-'), ',' order by id)
         from messages",
    )
    .await;
    assert_eq!(messages, "m-1:waiting:3,m-2:delivered:-");
    let senders: String = read_scalar(
        &path,
        "select group_concat(session_ref, ',' order by id) from senders",
    )
    .await;
    assert_eq!(
        senders,
        "claude.session:a,claude.session:b,claude.session:c"
    );
    let broken: i64 = read_scalar(&path, "select count(*) from pragma_foreign_key_check").await;
    assert_eq!(broken, 0);
    // 開き直しても、移行は増えない。
    let db = Db::open(&path).await.expect("開き直す");
    db.close().await;
    assert_eq!(contents(&path).await.1, [1, 2, 3, 4]);
    remove_db(&path);
}

/// pagetray 3.x の DB（移行は 0001〜0003）に送り手とメッセージの記録の行があっても、開く時に 0004 を当てて、送り手の列の名を
/// `actor_*` から `session_*` に替える。行の数と中身は替わらず、索引は `senders_actor` から `senders_session` に替わり、
/// 書き換えを断る trigger も残る。外のキーも崩れない。
#[tokio::test]
async fn a_database_from_3_x_renames_the_sender_columns_and_keeps_the_rows() {
    let at = "'2026-11-24T00:00:00.000Z'";
    let path = released_db(
        "upgrade-3-x",
        3,
        &[
            &format!(
                "insert into senders(actor_issuer, actor_ref, actor_id, actor_name, actor_kind, resolved_at, created_at)
                 values('tpm', 'claude.session:a', 'id-a', 't-1.swe.1', 'ai', {at}, {at}),
                       ('tpm', 'tpm.person:pm', null, null, null, null, {at})"
            ),
            &format!(
                "insert into messages(project, message_id, key, heading, from_name, to_name, text, sent_at, state,
                                      created_at, updated_at, sender_id)
                 values('ai', 'm-1', 'K-1', 'request', 't-1.swe.1', 'tpm', '本文', {at}, 'waiting', {at}, {at}, 1),
                       ('ai', 'm-2', null, 'reply', 'tpm', 't-1.swe.1', '返事', {at}, 'delivered', {at}, {at}, 2)"
            ),
        ],
    )
    .await;
    let rows = "select group_concat(id || ':' || {p}issuer || ':' || {p}ref || ':' || coalesce({p}id, '-') || ':' ||
                coalesce({p}name, '-') || ':' || coalesce({p}kind, '-') || ':' || coalesce(resolved_at, '-') || ':' ||
                created_at, ',' order by id) from senders";
    let before: String = read_scalar(&path, &rows.replace("{p}", "actor_")).await;
    assert_eq!(contents(&path).await.1, [1, 2, 3]);

    let db = Db::open(&path).await.expect("3.x の DB を開く");
    db.close().await;
    assert_eq!(contents(&path).await.1, [1, 2, 3, 4]);
    let after: String = read_scalar(&path, &rows.replace("{p}", "session_")).await;
    assert_eq!(after, before);
    let columns: String = read_scalar(
        &path,
        "select group_concat(name, ',' order by cid) from pragma_table_info('senders')",
    )
    .await;
    assert_eq!(
        columns,
        "id,session_issuer,session_ref,session_id,session_name,session_kind,resolved_at,created_at"
    );
    let indexes: String = read_scalar(
        &path,
        "select group_concat(name, ',' order by name) from sqlite_master
         where type = 'index' and name not like 'sqlite_autoindex_%'",
    )
    .await;
    assert_eq!(indexes, "messages_sent,senders_session");
    let triggers: String = read_scalar(
        &path,
        "select group_concat(name, ',' order by name) from sqlite_master where type = 'trigger'",
    )
    .await;
    assert_eq!(triggers, "senders_no_delete,senders_no_update");
    let messages: String = read_scalar(
        &path,
        "select group_concat(message_id || ':' || coalesce(sender_id, '-'), ',' order by id) from messages",
    )
    .await;
    assert_eq!(messages, "m-1:1,m-2:2");
    let broken: i64 = read_scalar(&path, "select count(*) from pragma_foreign_key_check").await;
    assert_eq!(broken, 0);
    // trigger は、名を替えた後も書き換えと消しを断る。
    let db = Db::open(&path).await.expect("開き直す");
    for sql in [
        "update senders set session_ref = 'x' where id = 1",
        "delete from senders where id = 1",
    ] {
        assert!(sqlx::query(sql).execute(db.write()).await.is_err(), "{sql}");
    }
    db.close().await;
    assert_eq!(contents(&path).await.1, [1, 2, 3, 4]);
    remove_db(&path);
}

/// 後の版（移行を足した版）が書いた DB は、書いた版で起こすよう言って断り、移行を 1 つも当てない
/// （この server の版 1 を当てていない DB でも、当てる前に断る）。この server の移行は 4 つなので、後の版の移行は 5。
#[tokio::test]
async fn a_database_from_a_later_version_is_refused_without_applying_migrations() {
    let ours = ours().await;
    for rows in [
        vec![(1, "init", ours.clone()), (5, "later", "00".repeat(48))],
        vec![(5, "later", "00".repeat(48))],
    ] {
        let path = ledger_db("refuse-later", &rows).await;
        let before = contents(&path).await;
        let e = match Db::open(&path).await {
            Ok(_) => panic!("後の版の DB を開いた（{rows:?}）"),
            Err(e) => e,
        };
        assert!(
            matches!(&e, OpenError::Migrate(MigrateError::VersionMissing(5))),
            "{e}"
        );
        assert!(
            e.to_string().contains("この server より新しい版の DB"),
            "{e}"
        );
        assert!(e.to_string().contains("移行 5"), "{e}");
        assert_eq!(contents(&path).await, before, "{rows:?}");
        remove_db(&path);
    }
}

/// 中身の違う移行を当てた DB は、ふつうの移行の誤りの訳で断る（後の版の訳を出さない）。
#[tokio::test]
async fn a_database_with_a_modified_migration_is_refused_as_a_migration_failure() {
    let path = ledger_db("refuse-modified", &[(1, "init", "00".repeat(48))]).await;
    let e = match Db::open(&path).await {
        Ok(_) => panic!("中身の違う移行の DB を開いた"),
        Err(e) => e,
    };
    assert!(
        matches!(&e, OpenError::Migrate(MigrateError::VersionMismatch(1))),
        "{e}"
    );
    assert!(e.to_string().starts_with("DB の移行に落ちた"), "{e}");
    assert!(!e.to_string().contains("新しい版"), "{e}");
    remove_db(&path);
}

/// binary も、後の版が書いた DB（この server の移行をみな当てた後に、後の版の移行を 1 つ当てた物）では起きずに 1 で終わり、
/// 後の版の訳を stdout と記録の置き場（DB の隣の logs/ の server.log と、終わり方の印の runs.log）に残す。
#[tokio::test]
async fn the_binary_refuses_a_database_from_a_later_version() {
    let path = temp_db("refuse-later-binary");
    let db = Db::open(&path).await.expect("この server の DB を作る");
    let newest: i64 = sqlx::query_scalar("select max(version) from _sqlx_migrations")
        .fetch_one(db.write())
        .await
        .unwrap();
    let later = newest + 1;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "insert into _sqlx_migrations (version, description, success, checksum, execution_time) \
         values ({later}, 'later', true, x'{}', 1)",
        "00".repeat(48)
    )))
    .execute(db.write())
    .await
    .unwrap();
    db.close().await;

    let mut child = common::server::command(&path, "127.0.0.1:0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("binary を起こす");
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            panic!("後の版の DB で起きたまま");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(status.code(), Some(1), "{stdout}{stderr}");
    let reason = format!(
        "この server より新しい版の DB（この server の migrations に無い移行 {later} を当ててある）"
    );
    assert!(
        stdout.contains(&reason),
        "stdout: {stdout}\nstderr: {stderr}"
    );
    let logs = path.with_file_name("logs");
    for file in ["server.log", "runs.log"] {
        let text = std::fs::read_to_string(logs.join(file)).unwrap_or_default();
        assert!(text.contains(&reason), "{file}: {text}");
    }
    remove_db(&path);
}
