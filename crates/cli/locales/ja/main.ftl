# CLI（pagetray）が出す字（日本語）。英語は ../en/main.ftl（同じ鍵と、同じ値の名。試験が突き合わせる）。
# 文は 1 行に書く（鍵 = 文）。help の字を替える時は、試験の写し（tests/fixtures/help/ja/）も一緒に直す。
# 節は大きく 2 つ: help の字（初めの 2 つの節。鍵は、コードが命令の木から機械で作る。src/help.rs）と、
# 出力の字（終わりの節。コードが鍵を字で名指す。src/i18n.rs の text・text_with）。

## help: 命令の説明（help-<命令の道>）と、引数の説明（help-<命令の道>-<引数の id>）。
## いちばん上の命令は help-pagetray で、その引数（どの命令にも付く）は help-<引数の id>。引数の id の `_` は `-` に替える。

help-pagetray = AI 同士のメッセージの記録の置き場（pagetray）を操作する
help-url = 置き場の URL
help-lang = 言語（無ければ、環境変数 PAGETRAY_LANG・LC_ALL・LC_MESSAGES・LANG から決める。どれも無ければ英語）

help-status = 置き場が生きているかと、サーバーの版を見る
help-status-json = JSON で出す

help-backup = DB の写し（SQLite の file 1 つ）を取る
help-backup-output = 写しを書く file（置かれたメッセージの本文がみな入る。repo にも CI にも置かない）

help-api = 置き場の API を直に呼ぶ（命令がまだ無い操作にも届く）
help-api-path = 置き場の中の path（`/api/messages` など）
help-api-method = HTTP の method（既定は GET。--input があれば POST）
help-api-fields = query の引数（`名=値`。何度でも書ける）
help-api-input = 要求の本文にする file（`-` は stdin）
help-api-content-type = 本文の種類（メッセージの記録を置く時は application/json）

help-completion = shell の補完の script を出す
help-completion-shell = shell の名

## help: 引数の値の名（value-<引数の id>）。この鍵が在る引数だけ、値の名を差し替える（無い引数は、コードに書いた名のまま）。

value-fields = 名=値

## 出力の字（stdout・stderr に出す文。out-<何の文か>）。コードが鍵を字で名指して引く（src/i18n.rs の text・text_with）。
## 日本語の字を替える時は、試験の写しの表（src/i18n.rs の JA_OUTPUT）も一緒に直す（roster と担当が、この日本語を読む）。
## 頭の「pagetray: 」と行の終わりの改行は、コードが足す。行をまたぐ出力は、行ごとの鍵に分ける。物の名や数え方を
## 値で埋めて文を使い回さない（言語で語順が変わるので、物ごとに文を分ける）。

# 置き場に頼む所（src/client.rs）。out-refused の what は「何をしようとしたか」の文（…-refused の鍵）、message は置き場の言う訳。
out-url-not-http = 置き場の URL は http:// で始める（相手は、この Mac の中の置き場だけ）: { $url }
out-refused = { $what }（{ $status } { $kind }）: { $message }
out-no-answer-in-time = 10 秒で答えが無い
out-request-unbuildable = 要求を組めない: { $error }
out-request-unbuildable-uri = 要求を組めない（{ $uri }）: { $error }
out-not-api-shape = 置き場（{ $url }）の答えが、API の形でない（置き場の URL が違う？）: { $error }
out-down = 置き場（{ $url }）が応えない: { $why }
out-content-type-not-header = 本文の種類（--content-type）を header にできない（{ $value }）: { $error }
out-answer-unreadable-in-time = 置き場の答えを読めない: 10 秒で読み終えない
out-answer-unreadable = 置き場の答えを読めない: { $error }
out-answer-stalled = 置き場の答えが { $seconds } 秒届かない（途中で止まった）
out-unknown-operation = 置き場（{ $url }）が、この CLI（pagetray { $version }）の呼ぶ操作を知らない（置き場の版が古い）。置き場を上げて、版を合わせる

# どの命令にも（src/main.rs・src/output.rs）
out-cannot-start = 動かせない: { $error }
out-cannot-write-output = 出力を書けない: { $error }
out-stdin-unreadable = stdin を読めない: { $error }
out-file-unreadable = file を読めない（{ $file }）: { $error }
out-no-delete = PAGETRAY_NO_DELETE が付いているので、消さない（何も消していない）

# status
out-status-refused = 置き場が生きていると答えなかった
out-status-store = 置き場: { $url }（{ $state }）
out-status-alive = 生きている
out-status-server-version = サーバーの版: { $version }
out-status-cli-version = pagetray の版: { $version }

# backup
out-backup-refused = 置き場が DB の写しを返さなかった
out-backup-cannot-write = 写しを書けない（{ $file }）: { $error }
out-backup-not-sqlite = SQLite の file でない
out-backup-stopped = 合図（{ $signal }）で止めた。書きかけの写しは消した（{ $file }）
out-backup-done = 写した: { $file }（{ $size } bytes）
out-signal-unavailable = 止める合図を受けられない: { $error }

# api
out-api-path = path は / で始める（/api/messages など）: { $path }
out-api-field = --field は 名=値 の形で書く: { $field }
out-api-refused = 置き場が { $status } { $kind } を返した: { $method } { $path }
