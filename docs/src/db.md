# DB の作り

置き場は、AI 同士のメッセージの記録と、その送り手を SQLite の file 1 つに持つ（置き場所は [動かす](run.md) の表の「DB」）。この章は、その中の表・列・一意と索引と、表どうしの結びを書く。読む人は、SQL を直す人と、[写し](run.md#db-の写しを取る) を `sqlite3` で開いて調べる人。

- **表を作るのは `crates/server/migrations/` の SQL**: サーバーが起きる時に、まだ当てていない物を当てる。当てた SQL は変えず、次の番号の file を足す（[開発](development.md) の「当てた移行の SQL は変えない」）。
- **この章と本物の DB は、試験が突き合わせる**: `crates/server/tests/schema_doc.rs` が、移行を当てた DB の表・列・型・空を許すか・主キーと一意と索引を、この章と比べる。表や列を変えたら、同じ PR でこの章も直す。試験が読むので、表ごとの節の形（見出し・列の表・「主キー:」「一意:」「索引:」の行）は崩さない。
- どの表も `strict`（列の型に合わない値は入らない）。時刻はみな UTC の ISO の形の字（`2026-11-21T12:34:56.789Z`）。

## 表どうしの結び

```mermaid
erDiagram
  senders |o--o{ messages : "messages.sender_id = id"
```

**外部キーは 1 つだけ**: `messages.sender_id` が `senders.id` を指す（`on delete restrict on update restrict`。1.1.0 から）。

- **接続ごとの決まり**: `Db::open` が、読む接続にも書く接続にも `PRAGMA foreign_keys = ON` と `PRAGMA recursive_triggers = ON` を付ける（SQLite では、どちらも接続ごとに効く）。移行を当てた後に `PRAGMA foreign_key_check` を流し、合わない行が 1 つでもあれば、サーバーは起きない。
- **送り手**: メッセージの記録の送り手を入れる時（「送った側」の書き込み）に、呼ぶ側が付随する id を書けば、`senders` に 1 行足し、その行から指す（同じ取引）。`senders` は足すだけの表で、書き換えも消しも trigger が断る。
- **メッセージの記録**: 消す道は無い。

## 落とした表（3.0.0）

2.x の DB にあった、ページと file の表は、3.0.0 の移行 `0003_drop_artifacts.sql` で落とした（ページと file は [artifact-shelf](https://github.com/uraitakahito/artifact-shelf) に移した）。指す側から先に落とす: `page_targets`（見た物）・`pages_fts`（全文の索引と、その影の表）→ `pages`（ページ）→ `files`（file）→ `files_removed`・`removed`（消した番号）。索引（`pages_created`・`pages_waiting`・`pages_sender`・`page_targets_target`・`files_created`・`files_sender`）は、表と一緒に消える。

- `senders` は落とさない。2.x でページと file の送り手として足した行も残る。
- **file の大きさ**: `VACUUM` は移行の取引の中では流せないので、移行では流さない。落とした表の空いた所は DB の file の中に残り（次に書く物が使う）、file は小さくならない。`GET /api/backup` の写しは `VACUUM INTO` で作るので、写しは小さい（[動かす](run.md) の「3.0.0 に上げる」は、この写しを新しい volume に入れる）。
- 当てた後の DB は、2.x の image では開かない（2.x の server は、自分の知らない移行 3 を当てた DB を断る）。

## `senders` — 送り手

メッセージの記録に送り手を入れた時の送り手 1 つが 1 行（0.6.0 から。2.x では、ページか file を置いた時にも足していた）。「送った側」の書き込みに、呼ぶ側が付随する id（`session_issuer`・`session_ref`）を書けば、記録の送り手が空の時に 1 行足す。置き場に castlist の URL（[動かす](run.md) の表の「設定」）があれば、その時に castlist に聞いた答え（セッションの id・名・種類）も残す。

| 列 | 型 | 空 | 意味 |
|---|---|---|---|
| `id` | integer | 不可 | 行の番号。`messages.sender_id` が指す（2.x では `pages.sender_id`・`files.sender_id` も） |
| `session_issuer` | text | 不可 | 付随する id を出した物（`tpm` など） |
| `session_ref` | text | 不可 | 付随する id（`<種類>:<値>`。`claude.session:…` など） |
| `session_id` | text | 可 | castlist のセッションの id。castlist に聞かなかった（置き場に castlist の URL が無かった）時は空 |
| `session_name` | text | 可 | castlist のセッションの名（その時の物）。聞かなかった時は空 |
| `session_kind` | text | 可 | castlist のセッションの種類（`ai`・`human`）。聞かなかった時は空 |
| `resolved_at` | text | 可 | castlist が答えた時刻（答えの `as_of`）。聞かなかった時は空 |
| `created_at` | text | 不可 | 行を足した時刻 |

- 主キー: `(id)`
- 索引: `senders_session` `(session_id)`
- 書く所: `Db::put_message`（メッセージの記録と同じ取引）。読む所: `Db::put_message`・`Db::list_messages`（記録に添える）。
- **足すだけ**: trigger `senders_no_update`・`senders_no_delete` が、書き換えと消しを `append-only: senders` で断る。
- **2.x の行**: 2.x でページと file を置いた時に足した行は、3.0.0 の移行（`0003_drop_artifacts.sql`）でページと file の表を落とした後も残る（どこからも指されない行になる。足すだけの表なので消さない）。
- **列の名（4.0.0）**: 3.x までの列の名は `actor_issuer`・`actor_ref`・`actor_id`・`actor_name`・`actor_kind`、索引は `senders_actor`。4.0.0 の移行 `0004_rename_session.sql` が、行の中身を替えずに `session_*` に替え、索引を `senders_session` に作り直した（trigger は列を名指さないので、そのまま）。当てた後の DB は、3.x の image では開かない（3.x の server は、自分の知らない移行 4 を当てた DB を断る）。
- **聞けた・聞かなかった**: `session_id`・`session_name`・`session_kind`・`resolved_at` が空の行は、castlist に聞かなかった送り手（「未確認」）。castlist に聞けなかった時・castlist が知らない送り手の時は、記録も送り手の行も、何も替えない（[API の仕様](api.md) の「送り手」）。
- `session_id` に外部キーは無い（セッションは castlist の DB にある）。

## `messages` — メッセージの記録

ほかの道具（roster）が配ったメッセージ 1 通の記録が 1 行（1.1.0 から）。「誰が誰に何を送り、いつ届いたか」を、呼ぶ側が書いたとおりに持つ。置き場は見せるだけで、配らず、状態を自分で決めず、期限を持たない。同じ project と id にもう 1 度置くと、別の行にならず、同じ行に書き足す。

| 列 | 型 | 空 | 意味 |
|---|---|---|---|
| `id` | integer | 不可 | 行の番号（一覧の頁の続きに使う） |
| `project` | text | 不可 | project の名（roster の状態の folder の名） |
| `message_id` | text | 不可 | メッセージの id（呼ぶ側が付ける。API の `id`） |
| `key` | text | 可 | Key。書かずに置けば空 |
| `heading` | text | 不可 | メッセージの見出しの名 |
| `from_name` | text | 不可 | 送り手の名（API の `from`） |
| `to_name` | text | 不可 | 受け手の名（API の `to`） |
| `text` | text | 不可 | 本文。字のまま（HTML として解釈しない） |
| `sent_at` | text | 不可 | 送った時刻（呼ぶ側が書いた物） |
| `state` | text | 不可 | 状態（`waiting`・`delivered`・`undeliverable`・`expired`・`carried`） |
| `delivered_at` | text | 可 | 届いた時刻（呼ぶ側が書いた物。初めに書かれた時刻を保つ）。まだ無ければ空 |
| `via` | text | 可 | どの時に渡したかの名。書いていなければ空 |
| `deliveries` | integer | 可 | 受け手に本文を出した回数（呼ぶ側が数えて書く）。書いていなければ空 |
| `reply_to` | text | 可 | 返事の先のメッセージの id（外部キーは無い。先の記録が無くてもよい）。書かずに置けば空 |
| `created_at` | text | 不可 | 置き場が初めて受けた時刻 |
| `updated_at` | text | 不可 | 最後に書き足された時刻（置いただけなら `created_at` と同じ） |
| `sender_id` | integer | 可 | 送り手（`senders.id`）。「送った側」の書き込み（状態が `waiting`・`carried`）に付随する id が書かれるまでは空 |

- 主キー: `(id)`
- 一意: `(project, message_id)`
- 索引: `messages_sent` `(sent_at)`
- 書く所: `Db::put_message`（置く・書き足す）。読む所: `Db::list_messages`・`Db::message_facets`（`GetMessageFacets`）。消す所は無い。
- **書き足しで替わる列**: `state`（今より強い状態の時だけ。前へだけ進む）・`deliveries`（大きい方）・`via`（状態を替えた時か、空の時だけ）・`delivered_at`・`sender_id`（どちらも、空の時だけ入る）・`updated_at`。ほかの列は、初めに置いた値のまま（[API の仕様](api.md) の「書き足しの決まり」）。
- `state` は、SQL の `check` で上の名だけを受ける。

## ほかの表

- `_sqlx_migrations`: sqlx が持つ表。当てた移行の番号と、その SQL の SHA-384 を覚えていて、起きる時に `crates/server/migrations/` の file と突き合わせる（合わなければ、移行を当てずに断る。後の版が書いた DB など。[API の仕様](api.md) の「データ」）。手で触らない。
