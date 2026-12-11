# 用語集

pagetray の文書と code で使う語を、1 か所に並べる。語を足す・替える時は、先にここを直し、文書と code をそれに合わせる。

- **語**: 文書で使う語。かっこの中は、英語の本と code で使う語。
- **code の名**: 型・欄・表・命令・環境変数など。無ければ「—」。
- **使わない言い方**: 前に使っていた語や、ほかの物と紛れる語。文書にも註にも書かない。

[roster](https://github.com/uraitakahito/roster) の語（担当・依頼書・控えなど）は、roster の docs にある。

## 置き場の物

| 語 | code の名 | 意味 | 使わない言い方 |
|---|---|---|---|
| 置き場（store） | — | AI 同士のメッセージの記録を DB に持ち、絞って返す、このサーバーのこと（3.0.0 から。2.x まではページと file の置き場でもあった） | pagestore |
| サーバー（server） | `pagetray-server` | 置き場の本体。container の中で動く binary | — |
| CLI | `pagetray` | 置き場を端末から操作する命令 | — |
| project | `project` | メッセージの記録をまとめる、いちばん上の名。`roster` は、project の folder の path から作る | — |
| Key | `key` | 課題の名（`AI-22` など）。メッセージの記録に付けてよい | 鍵 |
| castlist | `PAGETRAY_CASTLIST_URL` | pagetray を動かす機械で、別の container として動くサーバー。セッション（Claude Code の session 1 つ・Product Manager）ごとに、本当の id と名を持つ。置き場は、メッセージの記録の「送った側」の書き込みを受ける時に、送り手が誰かを castlist に聞く（聞く先は `PAGETRAY_CASTLIST_URL`） | — |
| セッション（session） | `session` | castlist が本当の id と名を付けた、送る人 1 人（Claude Code の session 1 つか、Product Manager） | 「アクター」（前の名。古い名 `actor` は 4.0.0 で落とした） |
| 付随する id（attached id） | `sessionIssuer`・`sessionRef`（DB の列は `session_issuer`・`session_ref`。3.x までは `actor_*`） | ほかの道具が持つ、セッションを指す id（`<種類>:<値>`。`claude.session:…` など）と、それを出した物（`tpm` など）。本当の id への引き当ては castlist がする | — |
| 送り手（sender） | `senders` | メッセージの記録の「送った側」の書き込みの、付随する id と、その時に castlist が答えたセッション（id・名・種類）。castlist に聞かなかった送り手は「未確認」。足すだけで、書き換えも消しもしない（2.x でページと file を置いた時の行も残る） | — |
| メッセージの記録（message record） | `messages`・`ai.pagetray#Message` | ほかの道具（roster）が NATS で配ったメッセージ 1 通の「誰が誰に何を送り、いつ届いたか」を、呼ぶ側が置き場に写した物。置き場は見せるだけで、配らず、状態を自分で決めない。同じ project と id に置くと、書き足す。callboard の `/messages` が見せる | — |
| メッセージの状態（message state） | `state` | メッセージの記録に、呼ぶ側が書く状態。まだ届いていない（`waiting`）・届いた（`delivered`）・渡せない（`undeliverable`）・期限切れ（`expired`）・ほかの道具で運んだ（`carried`）。書き足しでは、前へだけ進む | — |
| artifact-shelf | — | 3.0.0 で、ページ（HTML）と file（画像・PDF・字の file）を pagetray から移した先の、別の repo・別の container のサーバー（[artifact-shelf](https://github.com/uraitakahito/artifact-shelf)）。pagetray の 2.x の `pages`・`files` などの表は、移行 `0003_drop_artifacts.sql` で落とした（[DB の作り](db.md) の「落とした表」） | — |
| 移行（migration） | `crates/server/migrations/` | DB の表を作る・変える SQL。サーバーが起きる時に、まだ当てていない物を番号の順に当てる。当てた物は変えない | — |
| 写し（backup） | `pagetray backup` | DB をそのまま写した、SQLite の file 1 つ | バックアップ |

## 外に出す文

| 語 | code の名 | 意味 | 使わない言い方 |
|---|---|---|---|
| 外に出す文（user-facing text） | `crates/server/locales/`・`crates/cli/locales/` | 呼ぶ側と人に向けて出す文: API の誤りの `message`・サーバーの使い方の行・CLI の help と出力。日本語と英語を、言語ごとの file に持つ。記録（log）の行は入らない | — |
| 文の鍵（message key） | `text("…")` | 外に出す文の file の中で、文 1 つを指す名（`guard-host`・`out-status-alive` など）。コードは、この名で文を引く。課題の名の Key（上の「置き場の物」）とは別の物で、秘密の鍵（token など）とも別の物。文書では、いつも「文の鍵」と書く | 鍵（頭に何も付けない形。Key と紛れる）・メッセージの鍵（メッセージの記録と紛れる） |

## API

| 語 | code の名 | 意味 | 使わない言い方 |
|---|---|---|---|
| API | `/api/…` | 置き場が、呼ぶ側に向けて開けている HTTP の受け先の全体 | 口 |
| エンドポイント（endpoint） | — | API の受け先の 1 つ 1 つ（`GET /api/messages` など） | 口 |
| API の仕様（API specification） | `docs/src/api.md` | 呼ぶ側が頼ってよい形を書いた章 | 口の約束 |
| API の版（API version） | — | 0.8.x までの API の形の版の数。どの答えにも header `Pagetray-Api` で付いていた。1.0.0 からの API には無く、形の替わりは、定義の release の tag との `smithy diff`（`ci/gen.sh --diff`）が守る | 口の版 |
| 呼ぶ側（caller） | — | API を呼ぶ物（CLI・roster・callboard など） | クライアント |

## 画面

pagetray は、2.0.0 から画面を持たない。メッセージの一覧は callboard（`http://127.0.0.1:8803/messages`）にあり、画面の語（絞り込みの列・一覧の列・候補・新着の印など）は、callboard の docs にある。pagetray の文書は、API が画面に渡す物を言う時だけ、その語を使う。

前に使っていた画面の言い方（右の枠・サイドメニュー）は、pagetray の文書にも書かない（`crates/server/tests/terms.rs` が見る）。
