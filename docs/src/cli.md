# CLI

`pagetray` は、置き場（AI 同士のメッセージの記録の置き場）を端末から操作する命令。置き場の API（[API の仕様](api.md)）を HTTP で呼ぶ。相手は、この Mac の中（`127.0.0.1`）の置き場だけで、認証も設定の file も無い。

2.x の `page`・`file` の命令（`page list`・`page view`・`page put`・`page delete`・`page reply`・`page watch`・`file list`・`file view`・`file put`・`file delete`）は、3.0.0 で外した（ページと file は [artifact-shelf](https://github.com/uraitakahito/artifact-shelf) に移した）。打つと、知らない命令として code 2。

## 入れる

release に、macOS（arm64）用の binary が付いている。`gh` で取り、checksum を確かめてから置く。

```sh
cd "$(mktemp -d)"
gh release download v<version> -R uraitakahito/pagetray -p 'pagetray-v<version>-aarch64-apple-darwin.tar.gz*'
shasum -a 256 -c pagetray-v<version>-aarch64-apple-darwin.tar.gz.sha256
tar -xzf pagetray-v<version>-aarch64-apple-darwin.tar.gz -C ~/.local/bin pagetray
pagetray status
```

- browser で落とすと、macOS が開くのを止める（公証をしていない binary のため）。`gh` か `curl` で取る。
- Rust があれば、source からも入る: `cargo install --git https://github.com/uraitakahito/pagetray --tag v<version> --locked pagetray`（package の名。入る命令も `pagetray`）。
- 消す時は `rm ~/.local/bin/pagetray`。ほかに置く file は無い。

## 命令

| 命令 | すること |
|---|---|
| `pagetray status` | 置き場が生きているかと、サーバーの版と CLI の版を出す（`GetHealth`。`--json` は `url`・`server`・`cli`） |
| `pagetray backup -o <file>` | DB の写し（SQLite の file 1 つ）を取る（`GET /api/backup`。手の道） |
| `pagetray api <path>` | API を直に呼ぶ（手の道）。`-X <method>`・`-f <name>=<value>`・`--input <file>`・`--content-type <type>` |
| `pagetray completion <shell>` | shell の補完の script を出す（`bash`・`zsh`・`fish` など） |

旗の一覧は、どの命令も `--help` で出る。help と出力の字は、日本語か英語で出る（下の「言語」。この章に引く出力の字は、日本語の時の物）。メッセージの記録を置く・探す命令は無い（置くのは roster。読むのは `api` か callboard の画面）。

```sh
pagetray status
pagetray api /api/messages -f to=tpm -f state=waiting       # まだ届いていない、tpm 宛ての記録
pagetray api /api/messages/facets
(umask 077 && pagetray backup -o ~/pagetray-backups/pagetray-$(date +%Y%m%d-%H%M).db)    # 600 で作る（4.0.1 より後の版は umask 077 が無くても）。置き場は run.md の「DB の写しを取る」
```

### DB の写し（`backup`）

- 書きかけの `<file>.part-<pid>` に読みながら書き、SQLite の頭を見てから名を付け替える。落ちれば書きかけを消す。止める合図（Ctrl-C の SIGINT・SIGTERM）で止めた時も、書きかけを消してから 130（SIGTERM は 143）で終わる（書きかけには、メッセージの本文がみな入る）。
- 待つのは下の「呼び方」の形。途中で止まった・読めない答えは code 3（置き場が応えない）。

### 直に呼ぶ（`api`）

- `--input` があれば `POST`（無ければ `GET`）。メッセージの記録を置くのは `PUT` なので、`-X PUT` を付ける。
- 本文の種類は `--content-type`（既定 `application/json`）。header にできない値（改行など）は code 2。
- 断られれば、本文を出して code 1（`置き場が 400 ValidationException を返した` など）。知らない道（404 `UnknownOperationException`）も、打ち間違いが多いので code 4 にせず、ほかの断りと同じく code 1（code 4 にするのは、生成した操作と、CLI が自分で組む手の道だけ。下の「終わりの code」）。
- 送り手は、命令からは書かない。`api` で `sessionIssuer`・`sessionRef` を書くと、castlist に登録の無い送り手なら 400 `ValidationException`（`fieldList` に `/sessionRef`）で code 1。古い名 `actorIssuer`・`actorRef` で書いても 400（4.0.0 から）で code 1。出力の送り手は `session`（古い名 `actor` は 4.0.0 で落とした）。
- **`PAGETRAY_NO_DELETE`**: この環境変数が付いていると（空と `0` のほか）、`api` の `DELETE` は、何もせずに code 1 で止まる。置き場は、だれが消してよいかを見ない。消してよい人を呼ぶ側が決める時に、これを使う（`roster` は、担当を起こす時に付ける）。3.0.0 の置き場に消す操作は無いが、消す道を呼ばせない決まりとして残す。

## 設定

旗が環境変数より先、環境変数が既定より先。

| 旗 | 環境変数 | 既定 | 中身 |
|---|---|---|---|
| `--url` | `PAGETRAY_URL` | `http://127.0.0.1:8806` | 置き場の URL（`http://` だけ。`https://` は code 2）。3.0.0 で、既定の port を 8801 から 8806 にした |
| `--lang` | `PAGETRAY_LANG` | 環境の言語（無ければ英語） | help と出力の言語（`ja` か `en`）。下の「言語」 |
| — | `PAGETRAY_NO_DELETE` | 無し | 付いていれば、`api` の `DELETE` を止める |

環境変数の proxy（`HTTP_PROXY` など）は使わない。2.x の `PAGETRAY_PROJECT`・`PAGETRAY_ROLE`・`BROWSER` は、`page`・`file` の命令と一緒に読まなくなった。

## 言語

help と、stdout・stderr に出す字は、日本語か英語で出る（2.1.0 から）。言語は、起こす時に 1 度決める。

```sh
pagetray --lang ja status --help
PAGETRAY_LANG=ja pagetray status
```

- **決め方**: 旗 `--lang <ja|en>` → 環境変数 `PAGETRAY_LANG` → `LC_ALL` → `LC_MESSAGES` → `LANG` の順に見て、初めの空でない値で決める。`ja_JP.UTF-8` は `ja`、`en_US.UTF-8` は `en`。`C`・`POSIX`（`C.UTF-8` も）は英語。**どれも無い・`ja`・`en` のどちらでもなければ、英語**（2.0.0 までは、いつも日本語）。GNU の `LANGUAGE` は見ない。
- **`PAGETRAY_LANG` に書くのは、言語 1 つ**（`ja` か `en`）。`ja,en` のような並びは書けない（どちらでもない値として、英語になる）。`--lang` に `ja`・`en` のほかを書くと code 2。
- **`--lang` は、命令の前に書く**（`pagetray --lang en api …`）。命令の後ろに書いても効くが、`-` で始まる値を取れる位置（`api` の `-f` の値）のすぐ後ろに書いた `--lang` は、その値として読まれ、help と出力の言語に効かない。違うのは字の言語だけで、頼む物は変わらない。
- **サーバーへの頼みにも言語を付ける**: 決めた言語を、どの頼みにも `Accept-Language` で付ける（`api` の命令も）。置き場の誤りの文（[API の仕様](api.md) の「共通の決まり」の「誤りの文の言語」）が、CLI の言語と揃う。2.0.0 までの CLI は言語を付けないので、2.1.0 からの置き場に向けると、置き場の誤りの文だけが英語になる。
- **言語で変わらない物**: 終わりの code・`--json` の欄の名・置き場から受けた値。clap が自分で出す字（`Usage:`・`Options:`・`Print help`・引数の誤りの文）は、英語のまま。
- **補完の script**（`completion`）に入る説明は、script を作った時の言語の help の字。
- `roster` は、担当に `PAGETRAY_LANG=ja` を渡す。

## 呼び方

- 生成した操作（`GetHealth` などの定義の道）は、定義から作った client（`crates/pagetray-client/`）で呼ぶ。
- 手の道（DB の写し・`api` の命令）は、生成した client に無いので、同じ HTTP の client（`aws-smithy-http-client` の hyper の作りの connector。`Connector::builder().build_http()`）で直に呼ぶ。ureq は使わない。訳: 生成した client が hyper と tokio を引くので、ureq を足すと HTTP の client が 2 つになり、TLS の無い HTTP/1.1・接続を使い回さない・proxy を使わない・`Host` の決まりを 2 か所で守ることになる。1 つにすれば、決まりは `crates/cli/src/client.rs` の 1 か所で、依存も増えない。
- HTTP の設定は、置き場が castlist を呼ぶ時（[API の仕様](api.md) の「送り手」）と同じ: TLS の無い HTTP/1.1（features は `default-client` だけ）・接続を使い回さない（`pool_max_idle_per_host(0)`）・送り直さない（`RetryConfig::disabled()`）・環境変数の proxy を使わない・`Host: 127.0.0.1:<port>`（port は `--url` の物。無ければ付けない）で送り `Origin` は付けない（置き場は `Host` の port を外して 127.0.0.1・localhost でない要求を断る。CLI は browser でないので、つなぐ先の名がどうでも届くようにする）。
- 待つのは 1 度に 10 秒（つなぐ・送る・答えを読み終えるまで）。`backup` は、答えの頭まで（置き場が写しを作る間。置き場は 5 秒で 503 を返す）を 10 秒と数え、本文は切れ目ごとに 10 秒（10 秒何も届かなければ、止まった置き場として code 3）で、全部で何秒かかってもよい。訳: 置き場の時間切れも答えの頭までで、送る間は数えない。DB の写しは大きく、読み終えるまでを 10 秒と数えると、大きな DB の写しが取れなくなる。待ち続けると、途中で止まった置き場を待って戻らないので、届かない間だけを数える。

## 終わりの code

| code | 訳 |
|---|---|
| `0` | できた |
| `1` | 置き場が断った（`4xx`・`5xx`）。file に書けない時・`PAGETRAY_NO_DELETE` で止めた時も |
| `2` | 使い方の誤り（3.0.0 で外した `page`・`file` の命令を含む） |
| `3` | 置き場が応えない（つながらない・10 秒で答えない・答えが読めない・`backup` の本文が 10 秒届かない） |
| `4` | 置き場の API が、この CLI の話す形でない: 生成した操作か、CLI が自分で組む手の道に、生成した層が 404 `UnknownOperationException` を返した（この CLI の呼ぶ操作を知らない、定義より古い置き場）。`api` の命令の道では code 1（上の「直に呼ぶ」） |
| `130`・`143` | `backup` を止める合図（SIGINT・SIGTERM）で止めた（書きかけの写しは消した） |

誤りの訳は stderr に 1 行で出る。stdout には、頼んだ物だけが出る。

- API には版の header が無く、形の版は定義の release の tag との `smithy diff` が守る（[API の仕様](api.md) の「共通の決まり」）。置き場の版が CLI より古くて困るのは、CLI の呼ぶ操作が置き場に無い時だけ。それを code 1 の断りとせず、code 4 の「置き場を上げる」と分けて出す。
- 3.0.0 の CLI を 2.x の置き場（既定の port 8801）に向けるには、`--url http://127.0.0.1:8801` を付ける（`status`・`backup`・`api` は 2.x の置き場でも動く）。

## roster との関わり

メッセージの記録を置くのは roster（NATS で配ったメッセージの写しを、`PutMessage` で置く）。`pagetray` の CLI は、人の手元で置き場の様子を見る・写しを取るための道具で、メッセージを置く命令は持たない。ページと file は、artifact-shelf の物（使い方は artifact-shelf の docs）。
