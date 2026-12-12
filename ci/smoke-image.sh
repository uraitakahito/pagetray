#!/usr/bin/env bash
# image が、空の image の中で起き、メッセージの記録を置いて読めて、browser から来た書く要求を断り、画面の道と 2.x のページと
# file の道は 404 で、止める合図で終わり、起こし直しても残るか、前回の終わり方を次の起動で出すかを見る。終わりに、出した版
# （v1.0.0）が書いた volume を開いて（移行 0002・0003 を当てて）読めるかも見る（ghcr.io の v1.0.0 の image を digest で取る）。
# 使い方: ci/smoke-image.sh <image>
#   置く道は `PUT /api/projects/{project}/messages/{id}`、版は `GET /healthz` の JSON、断る答えは restJson1 の形（X-Amzn-Errortype）。
set -euo pipefail

usage='使い方: ci/smoke-image.sh <image>'
if [ "$#" -ne 1 ]; then
  echo "$usage" >&2
  exit 2
fi
image=$1
name=pagetray-smoke
url=http://127.0.0.1:8806
tmp=${RUNNER_TEMP:-/tmp}

up() {
  for _ in $(seq 1 40); do
    if curl -fsS "$url/healthz"; then return; fi
    sleep 0.5
  done
  return 1
}
# 後片付け: container の log を出してから、container と volume を消す（出した版の container $name-prev と、
# その volume をこの image で開いた $name-next も）。
cleanup() {
  for c in "$name" "$name-prev" "$name-next"; do
    if docker inspect "$c" >/dev/null 2>&1; then docker logs "$c" || true; fi
    docker rm -f "$c" >/dev/null 2>&1 || true
  done
  docker volume rm "$name-data" "$name-prev-data" >/dev/null 2>&1 || true
}
# macOS の bash 3.2 は、set -u の誤り（未定義の変数）で止まると、EXIT の trap を持つ script を 0 で終わらせる
# （trap の $? も 0）。落ちたのに通ったと見えないよう、finish で終えた時のほかは 0 を 1 に替える（ci/gen.sh と同じ形。t-4qug）。
finished=false
finish() {
  finished=true
  exit 0
}
trap 'status=$?; cleanup; if [ "$status" = 0 ] && ! $finished; then echo "NG: 途中で止まった（上の誤りを見る）" >&2; exit 1; fi' EXIT

# メッセージの記録の本文（要る欄だけ）。
message() {
  printf '{"heading":"request","from":"t-1.swe.1","to":"tpm","text":"%s","sentAt":"2026-11-24T00:00:00Z","state":"waiting"}' "$1"
}
json=(-H 'Content-Type: application/json')

docker run -d --name "$name" -p 127.0.0.1:8806:8080 -v "$name-data:/data" "$image"
up
curl -fsS -X PUT "${json[@]}" --data-binary "$(message 'image の中で動く')" "$url/api/projects/ci/messages/m-1" \
  | tee "$tmp/put.json"
jq -e '.project == "ci" and .id == "m-1" and .state == "waiting"' "$tmp/put.json" >/dev/null
# 同じ id にもう 1 度打てば、書き足す（状態は前へだけ進む）。
curl -fsS -X PUT "${json[@]}" \
  --data-binary '{"heading":"request","from":"t-1.swe.1","to":"tpm","text":"x","sentAt":"2026-11-24T00:00:00Z","state":"delivered","deliveredAt":"2026-11-24T00:00:01Z"}' \
  "$url/api/projects/ci/messages/m-1" | jq -e '.state == "delivered" and .text == "image の中で動く"' >/dev/null
# 版は GetHealth の答え。
curl -fsS "$url/healthz" | jq -e '.status == "ok" and (.version | length > 0)' >/dev/null
# browser から来た書く要求（Origin 付き）は、どれも断る。
code() { curl -s -D "$tmp/answer-head.txt" -o "$tmp/answer.json" -w '%{http_code}' "$@"; }
put="$url/api/projects/ci/messages/m-2"
for origin in 'http://127.0.0.1:8806' 'http://localhost:8806' 'https://evil.example' 'null'; do
  test "$(code -X PUT -H "Origin: $origin" "${json[@]}" --data-binary "$(message x)" "$put")" = 403
  # 断る答えは、生成した層の誤りと同じ restJson1 の形（header に型の名・本文は JSON の message）。
  tr -d '\r' <"$tmp/answer-head.txt" | grep -qix 'x-amzn-errortype: forbidden'
  jq -e '.message | length > 0' "$tmp/answer.json" >/dev/null
done
test "$(code -X PUT -H "Origin: $url" -H 'Sec-Fetch-Site: same-origin' "${json[@]}" --data-binary "$(message x)" "$put")" = 403
# 画面は無い（2.0.0 で外した。画面は callboard が持つ）。前の画面の道は 404 で、画面（HTML）を返さない。
# 2.x のページと file の道（3.0.0 で artifact-shelf に移した）も 404。
for path in / '/?project=ci' /ci/ /ci/K-1/ /messages /ci/K-1/result-1.html /ci/K-1/files/dot-1.png \
  /api/pages /api/files /api/pages/facets /api/reviews /api/files/rules; do
  test "$(code "$url$path")" = 404
  if tr -d '\r' <"$tmp/answer-head.txt" | grep -qi '^content-type: text/html'; then
    echo "NG: $path が画面を返した" >&2
    exit 1
  fi
done
test "$(code -X POST -H 'Content-Type: text/html' --data-binary '<p>x</p>' \
  "$url/api/projects/ci/keys/K-1/kinds/result/pages?role=tpm")" = 404
tr -d '\r' <"$tmp/answer-head.txt" | grep -qix 'x-amzn-errortype: unknownoperationexception'
# 断った物は、何も置いていない。
test "$(curl -fsS "$url/api/messages?project=ci" | jq -r '[.messages[].id] | join(" ")')" = 'm-1'
curl -fsS "$url/api/messages/facets" | jq -e '.projects == [{"value":"ci","count":1}]' >/dev/null
# 止める合図（SIGTERM）で、自分から終わるか（PID 1 は受け口が無いと合図を無視する）。
docker stop "$name"
test "$(docker inspect -f '{{.State.ExitCode}}' "$name")" = 0
docker start "$name"
up
# 終わり方の印（volume の logs/）: 止める合図で止めた後の起動は「きれいに止まった」と出す。
# （docker logs を grep -q に pipe でつながない: grep が先に終わると、書く側が SIGPIPE で落ち、pipefail で全体が落ちる）
docker logs "$name" >"$tmp/logs-1.txt" 2>&1
grep -q 'previous: stopped cleanly (' "$tmp/logs-1.txt"
# 合図なしで切った（SIGKILL）後の起動は「停止の印なし」と、最後に生きていた時刻を出す。
docker kill "$name"
docker start "$name"
up
docker logs "$name" >"$tmp/logs-2.txt" 2>&1
grep -q 'previous: no stop mark (.*; last alive 20' "$tmp/logs-2.txt"
# 残した記録は、止めずに読める。起こし直す前の問い合わせの行も、時刻つきで残っている。
curl -fsS "$url/api/logs" >"$tmp/logs.txt"
grep -q ' start version=' "$tmp/logs.txt"
grep -q 'uri=/api/projects/ci/messages/m-1' "$tmp/logs.txt"
curl -fsS "$url/api/messages?q=image" | jq -e '[.messages[].id] == ["m-1"]' >/dev/null
# backup は、SQLite の file 1 つ。
curl -fsS -o "$tmp/backup.db" "$url/api/backup"
head -c 16 "$tmp/backup.db" | grep -q 'SQLite format 3'
# 出した版（v1.0.0。digest で固める）が書いた volume を、この image が開いて読めるか（移行の file を替えると、ここで断られる）。
# 開く時に 0002（メッセージの記録の表）と 0003（ページと file の表を落とす）を当てる。
# port は同じ物を使うので、先の container は止める。送り手は書かない（castlist の設定が要らない）。v1.0.0 の image の中の
# server は 8080 で待ち受ける（port の割り当ては、host の側だけ）。
docker stop "$name" >/dev/null
prev_image=ghcr.io/uraitakahito/pagetray@sha256:612ba0d335e67ca2c91765c58e573b30ab76ace6c844e936099f32cea87ec8cd
docker run -d --name "$name-prev" -p 127.0.0.1:8806:8080 -v "$name-prev-data:/data" "$prev_image"
up
curl -fsS -X POST -H 'Content-Type: text/html' --data-binary '<title>prev</title><p>前の版が書いた</p>' \
  "$url/api/projects/ci/keys/K-1/kinds/result/pages?role=tpm" \
  | jq -e '.n == "1" and .path == "/ci/K-1/result-1.html"' >/dev/null
docker stop "$name-prev" >/dev/null
docker rm "$name-prev" >/dev/null
docker run -d --name "$name-next" -p 127.0.0.1:8806:8080 -v "$name-prev-data:/data" "$image"
up
# ページは落とした（道も無い）。メッセージの記録は置ける。
test "$(code "$url/api/pages?project=ci")" = 404
curl -fsS -X PUT "${json[@]}" --data-binary "$(message '前の版の DB に置いた')" "$url/api/projects/ci/messages/m-1" \
  | jq -e '.id == "m-1"' >/dev/null
test "$(curl -fsS "$url/api/messages?project=ci" | jq -r '[.messages[].id] | join(" ")')" = 'm-1'
echo "image は動く: ${image}"
finish
