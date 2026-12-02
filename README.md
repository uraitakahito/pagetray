# pagetray

AI 同士のメッセージの記録の置き場のサーバー。[roster](https://github.com/uraitakahito/roster) が NATS で配ったメッセージの「誰が誰に何を送り、いつ届いたか」の写しを DB（SQLite）に持ち、API で絞って探せるようにする。記録は callboard の `/messages` が見せる。pagetray はメッセージを配らない（写しを持つだけ）。
この Mac の中（`127.0.0.1:8806`）だけで使う。ページ（HTML）と file の置き場は、3.0.0 で [artifact-shelf](https://github.com/uraitakahito/artifact-shelf) に移した。

誤りの文は、頼みの `Accept-Language` の言語（日本語か英語）で返す（2.1.0 から。言語を付けない頼みには英語）。CLI の字は、`--lang` か環境変数 `PAGETRAY_LANG`（`ja`・`en`）で選ぶ（無ければ環境の言語、それも無ければ英語）。

A local-only server that stores copies of the AI-to-AI message records (who sent what to whom, and when it arrived) that roster delivers over NATS, in SQLite, and makes them searchable through its API. callboard's `/messages` shows them. Pages and files moved to [artifact-shelf](https://github.com/uraitakahito/artifact-shelf) in 3.0.0.

Error messages are returned in the language of the request's `Accept-Language` header (Japanese or English; English when no language is given, since 2.1.0). The CLI prints in the language chosen with `--lang` or the `PAGETRAY_LANG` environment variable (`ja` or `en`); without them it follows the locale, and falls back to English.

## ドキュメント

使い方・API の仕様・release の出し方・開発の手引きは、docs の site にある。

- **日本語** — <https://uraitakahito.github.io/pagetray/>
- **English** — <https://uraitakahito.github.io/pagetray/en/>

site は [`docs/`](docs/)（mdBook）から作り、release の tag（`v*`）を打った時に GitHub Pages に出す。版ごとに変えたことは [CHANGELOG.md](CHANGELOG.md)。

## 動かす

Apple Container（`container` CLI）で、release の image を動かす。`<version>` は [release](https://github.com/uraitakahito/pagetray/releases) の版。

```sh
container volume create pagetray-data-v2    # 初めての時だけ
container run -d --name pagetray.box \
  -p 127.0.0.1:8806:8080 \
  -v pagetray-data-v2:/data \
  -m 200M -c 1 \
  ghcr.io/uraitakahito/pagetray:v<version>
curl -s http://127.0.0.1:8806/healthz    # {"status":"ok","version":"<version>"}
```

`-p` には必ず `127.0.0.1:` を書く（書かないと LAN に開く）。2.x の `8801`・`8800` は、3.0.0 から artifact-shelf が使う。2.x から上げる時は、volume `pagetray-data-v1` の写しを `pagetray-data-v2` に入れる（site の「動かす」の「3.0.0 に上げる」）。digest の確かめ・送り手を castlist に聞く設定・確かめる・DB の写しを取る・写しから戻す・止める・版を上げるは、site の「[動かす](https://uraitakahito.github.io/pagetray/run.html)」にある。

## CLI

`pagetray` は、置き場を端末から操作する命令（状態を見る・DB の写し・API を直に呼ぶ。既定の URL は `http://127.0.0.1:8806`）。release に macOS（arm64）用の binary が付いている。入れ方と命令の一覧は、site の「[CLI](https://uraitakahito.github.io/pagetray/cli.html)」にある。

```sh
gh release download v<version> -R uraitakahito/pagetray -p 'pagetray-v<version>-aarch64-apple-darwin.tar.gz*'
shasum -a 256 -c pagetray-v<version>-aarch64-apple-darwin.tar.gz.sha256
tar -xzf pagetray-v<version>-aarch64-apple-darwin.tar.gz -C ~/.local/bin pagetray
pagetray status
```

## docs を手元で見る

道具の入れ方は、site の「[開発](https://uraitakahito.github.io/pagetray/development.html)」の「この本を直す」にある。

```sh
ci/docs-build.sh
python3 -m http.server -d docs/book    # http://localhost:8000/
```

## License

[MIT](LICENSE)
