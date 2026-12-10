# pagetray のサーバーが外に出す文（日本語）。鍵は `<所>-<中身>`。英語は ../en/main.ftl（同じ鍵と、同じ値の名を持つ。試験が見る）。
# 日本語の字は、roster と担当が読む。字を替える時は、tests/locales.rs の写しと CHANGELOG を一緒に直す（roster は、いつも日本語を頼む）。

## 守りの層（src/guard.rs）

guard-host = Host は 127.0.0.1 か localhost だけを受ける
guard-origin = browser の中のページからは書けない
guard-timeout-seconds = 時間がかかりすぎた（{ $n } 秒）。少し待ってから送り直す
guard-timeout-ms = 時間がかかりすぎた（{ $n } ms）。少し待ってから送り直す
guard-too-large = 本文が大きすぎる（{ $mib } MiB まで）
guard-unreadable-body = 本文が読めない

## 手の道（src/hand.rs）

logs-missing = 記録の置き場が無い

## どの操作にも共通の誤り（src/errors.rs）

internal = pagetray の中で失敗した（記録を見る）
busy = 混んでいる。少し待ってから送り直す

## 書く引数と、道の project・key・id（src/checks.rs・messages.rs）

project-reserved = project に .・..・api は使えない
key-dots = key に . と .. は使えない
id-dots = id に . と .. は使えない
session-pair = sessionIssuer と sessionRef（送り手）は、両方書くか、両方書かない（古い名 actorIssuer と actorRef も同じ）
session-mismatch = sessionIssuer・sessionRef と、古い名 actorIssuer・actorRef の値が違う。sessionIssuer と sessionRef だけを書く
time-milliseconds = { $name } はミリ秒まで
time-range = { $name } は 0001 年から 9999 年までの時刻

## 送り手（src/checks.rs・castlist.rs）。castlist に聞けない訳は、言語で語順が違うので、訳ごとに文を分ける

# 別の repo の roster が、この日本語の字の頭（「castlist に登録の無い送り手」）で見分けている（roster の
# cli/src/commands/store.ts の UNREGISTERED。roster は、いつも Accept-Language: ja を付ける）。字を替えない。
sender-unregistered = castlist に登録の無い送り手（{ $ref }）
castlist-timeout = castlist に聞けない（1 秒で答えが無い）。少し待ってから送り直す
castlist-unconnected = castlist に聞けない（つながらない）。少し待ってから送り直す
castlist-status = castlist に聞けない（castlist が { $status } を返した）。少し待ってから送り直す
castlist-unreadable = castlist に聞けない（答えが読めない）。少し待ってから送り直す
castlist-shape = castlist に聞けない（答えの形が合わない）。少し待ってから送り直す
castlist-missing = castlist に聞けない（答えに、聞いた送り手が無い）。少し待ってから送り直す

## 頁の印（src/token.rs）

token-broken = nextToken が読めない（前の答えの nextToken を、そのまま渡す）
token-other-messages = nextToken が読めない（メッセージの検索の nextToken ではない）
token-other-sort = nextToken は、同じ sort の答えの物を渡す

## 起こす binary（src/main.rs）。頼みが無いので、環境の言語（LC_ALL → LC_MESSAGES → LANG）で出す

usage = 使い方: pagetray-server（image の中では /pagetray-server。環境変数 PAGETRAY_DB・PAGETRAY_LISTEN などで起きる。引数は取らない）
