# 動かす

Apple Container（`container` CLI）で、release の image を動かす。`127.0.0.1` だけで待ち受け、LAN にもインターネットにも開かない。

| 物 | 値 |
|---|---|
| image | `ghcr.io/uraitakahito/pagetray:v<version>`（[release](https://github.com/uraitakahito/pagetray/releases) に digest がある。arm64） |
| container | `pagetray.box`（1.2.0 から。前の名は `pagetray`。`127.0.0.1:8806` → 中の 8080。3.0.0 から。メモリは Apple Container の下限の 200 MiB、CPU は 1） |
| URL | `http://127.0.0.1:8806`（API）。2.x の `8801`・`8800` は、3.0.0 からページと file の置き場の artifact-shelf が使う |
| DB | 名前つきの volume `pagetray-data-v2`（中の `/data/pages.db`。file の名は 2.x のまま。3.0.0 から。2.x の `pagetray-data-v1` は、上げる時に写した: 下の「3.0.0 に上げる」）。Mac の folder は mount しない |
| 記録 | 同じ volume の `/data/logs/`（0.7.0 から。合わせて 4 MiB と 64 KiB まで）。下の「落ちた後に調べる」 |
| 設定 | 環境変数 `PAGETRAY_DB`（既定 `/data/pages.db`）・`PAGETRAY_LISTEN`（既定 `0.0.0.0:8080`）。image の既定のままでよい。`PAGETRAY_CASTLIST_URL`（0.6.0 から。既定は無し）は下の「送り手を castlist に聞く」 |

誤りの文（`message`）は、頼みの `Accept-Language` の言語（日本語か英語）で返る（2.1.0 から）。言語を付けない頼み（素の `curl` など）には英語で返るので、日本語で読むには `-H 'Accept-Language: ja'` を付ける。CLI（`pagetray`）の字は、`PAGETRAY_LANG=ja` か `--lang ja` で日本語になる（[CLI](cli.md) の「言語」）。記録（log）の行は英語（起こす時の誤りの字は、日本語のまま）。

pagetray が持つのは、AI 同士のメッセージの記録の写しだけ（3.0.0 から）。メッセージを送る・配るのは roster（NATS）で、pagetray を止めても、送る・配るは続く（止めている間の記録の写しが残らないだけ）。記録の画面は callboard の `http://127.0.0.1:8803/messages` にある。ページと file は [artifact-shelf](https://github.com/uraitakahito/artifact-shelf) に移した。

`roster` を使う Mac では、container と volume に触る命令を `roster infra run pagetray -- <命令>` で打つ（この repo の `.claude/roles/config.jsonc` と、roster の設定が、環境 `pagetray` を「TPM に相談」の手続きで宣言している）。下の命令は、その頭を省いて書いてある。使う版は、roster の `.pagetray-version`（roster の cli と合わせてある版）。

## 送り手を castlist に聞く

castlist の居場所は、環境変数 `PAGETRAY_CASTLIST_URL` で書く（`http://<host>:<port>` の形だけ。後ろの `/` は無くてよい）。pagetray は、container の中から castlist に聞く。

| 環境変数 | 使う所 | 本番の値 |
|---|---|---|
| `PAGETRAY_CASTLIST_URL` | pagetray が、container の中から castlist に送り手を聞く先。container の中の `127.0.0.1` は container 自身なので、host の port には届かない | `http://castlist.box:8080`。castlist の container `castlist.box` の port 8080 に、名でつなぐ（既定の network では、Apple Container の DNS が domain `box` の名を答える） |

`PAGETRAY_CASTLIST_URL` を書くと、付随する id を付けて置かれたメッセージの記録（「送った側」の書き込み）の送り手を、受けたその時に castlist に聞いて残す（[API の仕様](api.md) の「送り手」）。本番では、下の「起こす」の `container run` に `-e PAGETRAY_CASTLIST_URL=http://castlist.box:8080` を足す。

- 書かなければ、castlist に聞かず、付随する id だけを残す（記録の `sender` は `issuer`・`ref` だけ）。
- 書いた時は、castlist が止まっている・1 秒で答えない間、付随する id を付けた置く要求は `503` で断られる（何も置かない）。付けない要求は前のまま置ける。
- 形が `http://<host>:<port>` でなければ、サーバーは起きない。起きた時の log の頭の行の後ろに ` castlist=<聞く先>` が付く。
- 1.x で足していた `-e PAGETRAY_CASTLIST_LINK_URL=…` は、2.0.0 から読まない（残しても、形の違う値でも起きる）。起こす命令から外してよい。
- castlist へは、つなぐ先に関わらず `Host: 127.0.0.1` で送る（castlist は `Host` が `127.0.0.1`・`localhost` でない要求を断るので、`castlist.box` の名でつないでも、`Host` は変えない）。

## 起こす

```sh
container image pull ghcr.io/uraitakahito/pagetray:v<version>
container image inspect ghcr.io/uraitakahito/pagetray:v<version> | grep -o '"digest" *: *"sha256:[0-9a-f]*"'   # release の digest がこの中にあるか
container volume create pagetray-data-v2                        # 初めての時だけ
container run -d --name pagetray.box \
  -p 127.0.0.1:8806:8080 \
  -v pagetray-data-v2:/data \
  -m 200M -c 1 \
  ghcr.io/uraitakahito/pagetray:v<version>
```

- container の名は `pagetray.box`（1.2.0 から、この本はこの名で書く）。同じ network の container（画面を出す callboard）が、名 `pagetray.box` で pagetray に届く（Apple Container の DNS は、domain `box` の付いた名だけを答える。`pagetray` の名では引けない）。host からの URL は `http://127.0.0.1:8806`。前の名 `pagetray` で動かしている container は、下の「版を上げる」の時に、前の名で止めて消してから、この名で起こす（volume はそのまま付く）。
- digest の見方: `container image list` に出る digest は、Apple Container が付ける別の値。release の digest は、`container image inspect` の `variants` の中の `digest` に出る。

> [!WARNING]
> `-p` には必ず `127.0.0.1:` を書く。`-p 8806:8080` と書くと LAN に開く。

- 8806 が使われていたら別の port にする。roster が記録を写す先の URL は、roster の設定で合わせる（roster の docs）。
- 起きる時に、まだ当てていない移行の SQL（`crates/server/migrations/`）を DB に当てる。

## 確かめる

1. `container list` で `pagetray.box` が `running`。
2. `lsof -nP -iTCP:8806 -sTCP:LISTEN` が `127.0.0.1:8806` だけを出す（`*:` で始まる行があれば LAN に開いている）。
3. `curl -s http://127.0.0.1:8806/healthz` が `{"status":"ok","version":"<version>",…}` を返す（`version` が起こした版。3.1.0 からは `legacySenderQueries` も付く）。
4. `container logs pagetray.box` の頭の 2 行が、前回の終わり方（`previous: …`。下の「落ちた後に調べる」）と、`pagetray <version> listen=0.0.0.0:8080 db=/data/pages.db` で終わる行（0.7.0 から、どの行も頭に時刻と `INFO` などの重さが付く。castlist に聞く時は、後ろに ` castlist=http://castlist.box:8080`）。
5. `container stats --no-stream pagetray.box` のメモリが数 MiB〜20 MiB ほど（初めて起こした直後と、たくさん置いた直後は、OS が file を覚えている分で 50 MiB を超えることがある。起こし直すと戻る）。
6. `curl -s 'http://127.0.0.1:8806/api/messages?maxResults=1'` が、一番新しいメッセージの記録を返す（roster が写していれば）。

## DB の写しを取る

**版を上げる前と、volume に触る前**に取る。動かしたまま取れる。

```sh
mkdir -p -m 700 ~/pagetray-backups
B=~/pagetray-backups/pagetray-$(date +%Y%m%d-%H%M).db
(umask 077 && curl -fsS -o "$B" http://127.0.0.1:8806/api/backup)
sqlite3 "$B" 'select count(*) from messages'    # 開けて、件数が合うか
```

- 置き場は `~/pagetray-backups/`（無ければ本人だけが入れる 700 で作る）。file は `umask 077` で、作る時から本人だけが読める 600 にする（中身はメッセージの記録の本文）。CLI の `pagetray backup -o <file>` も、4.0.1 より後の版は file を作る時から 600 にする（4.0.1 までは umask のままの mode なので、`(umask 077 && pagetray backup -o "$B")` と打つ）。CLI は folder を作らないので、先に上の `mkdir` を打つ。
- 名に日時を入れるのは、写しを取り直した時に前の物を上書きしないため。

写しには、メッセージの記録の本文がみな入っている。この repo にも CI にも置かない。

写しの中の表と列は [DB の作り](db.md) にある。

## 写しから戻す

volume を失った・DB が壊れた時。戻す間、メッセージの記録の写しは残らない（送る・配るは roster が続ける）。

```sh
container stop pagetray.box
container run --rm \
  -v pagetray-data-v2:/data -v "$HOME/pagetray-backups:/in:ro" \
  docker.io/library/rust:1.100.0-alpine \
  sh -c 'rm -f /data/pages.db-wal /data/pages.db-shm && cp /in/pagetray-<timestamp>.db /data/pages.db'
container start pagetray.box
```

- 動かす image は空で `cp` も無いので、file を volume に入れる時だけ、shell のある image を借りる（上は `Containerfile` の build の段と同じ物。何でもよい）。
- 起こしたら「確かめる」をする。
- 写しが 2.x の物（ページと file の表がある物）でもよい。3.0.0 は、起きる時に移行 0003 を当ててページと file の表を落とす。
- 写しが無ければ、空の volume で起こす（前の記録は戻らない。roster が写すのは、起こした後のメッセージから）。

## 落ちた後に調べる

0.7.0 から、pagetray は自分の終わり方と、時刻つきの記録を volume の `/data/logs/` に残す。`container logs` は container を起こし直すと頭から書き直されるが、こちらは起こし直しても、版を上げても残る。

| file | 中身 | 上限 |
|---|---|---|
| `server.log`・`server.log.1`〜`server.log.3` | 時刻（UTC）つきの行。`container logs` に出る行と、問い合わせごとの 1 行（method・path・status・かかった時間） | 1 つ 1 MiB、合わせて 4 MiB。超える前に回し、一番古い物を消す |
| `runs.log` | 終わり方の印。起きた・止める合図を受けた・閉じ終えた・panic・誤りで終わった、を 1 行ずつ | 64 KiB。超える前に、古い半分を落とす |
| `alive` | 生きている印の時刻。30 秒ごとに上書きする | 数十 byte |

読むのは `curl -s http://127.0.0.1:8806/api/logs`（止めなくてよい。印と記録を、古い順の字で返す）。pagetray が起きない時は、止めたまま volume を別の container に付けて読む（volume は、動いている container と同時には付けられない）:

```sh
container run --rm -v pagetray-data-v2:/data docker.io/library/rust:1.100.0-alpine \
  sh -c 'cat /data/logs/runs.log; tail -n 200 /data/logs/server.log'
```

起きるたびに、前回の終わり方を 1 行で出す（`container logs pagetray.box` の頭と、`server.log`）。

| 行 | 前回に起きたこと | 次に見る所 |
|---|---|---|
| `previous: none (first start)` | 印が無い。初めて起きた | — |
| `previous: stopped cleanly (…)` | 止める合図（`container stop` など）を受けて、閉じ終えた | 誰が止めたかは、pagetray からは見えない。機械の側の記録を見る |
| `previous: got a stop signal but did not finish (…)` | 止める合図は受けたが、閉じ終える前に切られた | 同じ |
| `previous: panicked (…)` | pagetray の中の誤り。行に、場所（file と行の番号）と文が入る | その場所と、`server.log` のその時刻の前の行 |
| `previous: failed (…)` | 起きられずに終わった（DB を開けない・移行に落ちた・待ち受けられない）。行に訳が入る | 行の訳 |
| `previous: no stop mark (…; last alive …)` | 合図も来ず、何も書けずに終わった（SIGKILL・メモリ不足・VM ごと切られた）。`last alive` は最後に生きていた時刻で、落ちたのはその後の 30 秒の内 | `server.log` のその時刻の前の行と、機械の側の記録 |

- 4 MiB に入るのは、問い合わせの行でおよそ 2 万行。
- 記録を書けない時（volume が満ちた、など）も pagetray は動く。行は捨て、`container logs` には、書けなくなった時と戻った時に 1 行ずつ出る。
- 「DB の写しを取る」の写しに、記録は入らない。

## 止める・Mac を起こし直した後

- 止めている間、メッセージの記録の写しは残らない（roster が置けずに断られる。メッセージを送る・配るのは NATS で続く）。止めるのは `container stop pagetray.box`。DB は volume に残る。
- Mac を起こし直すと止まったままになる。`container system start` の後に `container start pagetray.box` を打ち、「確かめる」をする。
- volume（`pagetray-data-v2`）は消さない。2.x の `pagetray-data-v1` も、3.0.0 で動くと確かめてしばらくは、戻す時のために残す。

## 版を上げる

1. [CHANGELOG.md](https://github.com/uraitakahito/pagetray/blob/main/CHANGELOG.md) で、API の形が替わるか・移行の SQL が足されるか・先に上げておく呼び手があるかを見る（2.x から 3.0.0 へは、下の「3.0.0 に上げる」の手順。2.1.0 は、言語を付けない頼みの誤りの文が英語に変わるので、roster と callboard を先に上げる。移行が足された版は、当てた後に前の版へ戻せない。1.0.0 から後の server は、自分より新しい版が移行を足した DB では起きない）。
2. 新しい版の image を pull し、digest を release の値と見比べる。
3. 「DB の写しを取る」をする。
4. `container stop pagetray.box`・`container delete pagetray.box` の後、新しい版で「起こす」の `container run` を打ち、「確かめる」をする（volume はそのまま付く）。前の名 `pagetray` で動かしている時は、止める・消すを前の名で打つ（起こすのは、新しい名 `pagetray.box`）。
5. 駄目なら、`container delete pagetray.box` の後、前の版で `container run` を打つ（移行が足されていなければ、同じ volume で起きる。足されていたら、3 の写しから戻す）。
6. 古い image は `container image delete` で消す。

## 3.0.0 に上げる

3.0.0 は、ページと file を [artifact-shelf](https://github.com/uraitakahito/artifact-shelf) に移し、pagetray にメッセージの記録だけを残す版。port は `8806` に、volume は `pagetray-data-v2` に替わる。移行 `0003_drop_artifacts.sql` がページと file の表を落とし、当てた後は 2.x の image で開けないので、2.x の volume `pagetray-data-v1` には触らず、その写しを新しい volume に入れて上げる（戻す道を残す）。

1. 戻すための控えに、2.x が動いている間に写しを取る（`8801` の 2.x。移すのには使わない。止めるまでに置かれた物が入らないため）:

   ```sh
   mkdir -p -m 700 ~/pagetray-backups
   (umask 077 && curl -fsS -o ~/pagetray-backups/pagetray-v2-switch.db http://127.0.0.1:8801/api/backup)
   sqlite3 ~/pagetray-backups/pagetray-v2-switch.db 'select count(*) from messages'
   ```

2. 2.x を止めて消す（`container stop pagetray.box`・`container delete pagetray.box`）。volume `pagetray-data-v1` は消さない。ここから、ページは置けず、メッセージの記録の写しも入らない。
3. 止めた後に、shell のある image を借りて、`pagetray-data-v1` を読むだけ（`:ro`）で付け、`pages.db`（と `-wal`・`-shm` があれば一緒に）を新しい volume に写す:

   ```sh
   container volume create pagetray-data-v2
   container run --rm -v pagetray-data-v1:/old:ro -v pagetray-data-v2:/new \
     docker.io/library/rust:1.100.0-alpine sh -c 'cp /old/pages.db* /new/'
   ```

4. ページと file は、artifact-shelf の docs の「pagetray の DB から移る」で、同じ `pagetray-data-v1` から artifact-shelf に移し、artifact-shelf を `8801`・`8800` で起こす。

5. 3.0.0 を、上の「起こす」の `container run`（`-p 127.0.0.1:8806:8080`・`-v pagetray-data-v2:/data`）で起こし、「確かめる」をする。起きる時に移行 0002（まだなら）と 0003 を当てる。`curl -s 'http://127.0.0.1:8806/api/messages?maxResults=1'` が、止める前の記録を返し、`curl -s -o /dev/null -w '%{http_code}' 'http://127.0.0.1:8806/api/pages'` が `404`。
6. 駄目なら、`container delete pagetray.box` の後、2.x の image を前の起こし方（`-p 127.0.0.1:8801:8080 -p 127.0.0.1:8800:8080 -v pagetray-data-v1:/data`）で起こす（artifact-shelf と port が重なるので、先に artifact-shelf を止める）。`pagetray-data-v1` は 2 で止めた時のまま。
7. 3.0.0 で落ち着いたら、`pagetray-data-v1` を消してよい（消すのは TPM 担当に相談してから）。

- **file の大きさ**: 0003 はページと file の表を落とすが、移行の取引の中では `VACUUM` を流せないので、`pagetray-data-v2` の `pages.db` は、写した時の大きさのまま（空いた所は次に書く物が使う）。小さくしたければ、3.0.0 で起きた後に「DB の写しを取る」をし（`VACUUM INTO` で作るので小さい）、その写しで「写しから戻す」をする。
