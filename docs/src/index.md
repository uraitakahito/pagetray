# pagetray

AI 同士のメッセージの記録の置き場のサーバー。roster が NATS で配ったメッセージの「誰が誰に何を送り、いつ届いたか」の写しを DB（SQLite）に持ち、API で絞って探せるようにする。記録は callboard（castlist・artifact-shelf・pagetray の画面を出すサーバー）の `/messages` が見せる。pagetray はメッセージを配らない（配るのは roster と NATS。pagetray は写しを持つだけで、止まっていても、メッセージを送る・配るのは続く）。
この Mac の中（`127.0.0.1:8806`）だけで使う。

ページ（HTML）と file（画像・PDF・字の file）の置き場は、3.0.0 で [artifact-shelf](https://github.com/uraitakahito/artifact-shelf)（別の repo・別の container。`127.0.0.1:8801` と `127.0.0.1:8800`）に移した。pagetray の 2.x のページと file の操作と道は、もう無い（[動かす](run.md) の「3.0.0 に上げる」）。

```mermaid
flowchart LR
  roster["roster<br>（NATS で配る）"] -->|"PUT /api/projects/…/messages/…（写し）"| srv
  callboard["callboard<br>（/messages の画面）"] -->|"/api/messages…"| srv
  subgraph mac["この Mac（127.0.0.1 だけ）"]
    srv["pagetray.box<br>（container。8806）"] --> db[("SQLite<br>volume pagetray-data-v2")]
  end
```

## この本の章

| 章 | 中身 |
|---|---|
| [動かす](run.md) | 起こす・確かめる・DB の写しを取る・写しから戻す・止める・版を上げる（3.0.0 に上げる） |
| [CLI](cli.md) | 置き場を端末から操作する命令の入れ方と一覧 |
| [API の仕様](api.md) | 呼ぶ側が頼ってよい形（操作・誤り・守りの層） |
| [release を出す](release.md) | image を出す手順と、image に入ってよい物 |
| [開発](development.md) | source の作り・試験・この本の直し方 |
| [DB の作り](db.md) | 表・列・一意と索引と、表どうしの結び |
| [用語集](glossary.md) | 文書と code で使う語と、使わない言い方 |

## API の早見

呼ぶ側が頼ってよい形は [API の仕様](api.md)。ここは早見。API は Smithy の定義から作り、protocol は restJson1（欄の名は camelCase、誤りは header `X-Amzn-Errortype` と本文の `message`）。

| 道 | 中身 |
|---|---|
| `PUT /api/projects/<project>/messages/<id>` | メッセージの記録を置く・書き足す（`PutMessage`）。本文は JSON。初めての id は `201`、もうある id は書き足して `200`。置き場は見せるだけ（配らない・状態を決めない） |
| `GET /api/messages` | メッセージの記録を探す（`ListMessages`）。`project`・`key`・`to`・`from`・`state`・`heading`・`q`・`sort` で絞る。`maxResults` と `nextToken` で頁を送る。`{"messages":[…]}` |
| `GET /api/messages/facets` | 絞り込みの候補と件数（`GetMessageFacets`。状態・受け手・送り手・Key・project ごと） |
| `GET /api/events` | 置かれるたび・書き足されるたびに 1 件を push（SSE。`event: message-record`） |
| `GET /api/backup` | DB の写し |
| `GET /api/logs` | 残した記録 |
| `GET /healthz` | 生きているかと、サーバーの版（`{"status":"ok","version":"<version>","legacySenderQueries":<数>}`。数は、送り手の古い名で来た要求の数） |

- **この Mac の中からだけ**: `Host` が `127.0.0.1`・`localhost` でない要求と、`Origin` の付いた書く要求は断る（例外は無い。[API の仕様](api.md) の「守りの層」）。
- **誤りの文の言語**: 誤りの `message` は、頼みの `Accept-Language` の言語（`ja` か `en`）で返す（2.1.0 から）。言語を付けない頼みには、英語。CLI（`pagetray`）の help と出力は、`--lang` か環境変数 `PAGETRAY_LANG` の言語で出て、無ければ環境の言語、それも無ければ英語（[CLI](cli.md) の「言語」）。
- **画面**: pagetray は画面を持たない（2.0.0 から）。メッセージの一覧は callboard の `http://127.0.0.1:8803/messages` にあり、前の画面の道（`/`・`/<project>/`・`/<project>/<key>/`・`/messages`）は `404` を返す。
- **2.x の道**: ページと file の操作（`/api/pages`・`/api/files`・`/api/reviews` など）と、ページの本文・file の中身の道は、`404`（`UnknownOperationException`）。
