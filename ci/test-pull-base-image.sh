#!/usr/bin/env bash
# ci/pull-base-image.sh の試験。偽の docker を PATH の頭に置き、取れる・途中で落ちる・止まる・在らない・月の上限で断られる、の形で打つ。
# 網にも本物の docker にも触らない。期待と違えば、その場合を出して exit 1。CI の job `test` が流す。
# 使い方: ci/test-pull-base-image.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
script="$here/pull-base-image.sh"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail=0

# 偽の docker: `docker pull <ref>` の回ごとに、plan.txt の次の行のとおりに振る舞い、打たれた引数を calls.txt に書く。
#   ok = 取れる・hang = 答えずに止まる・stuck = 止まり、終われの合図（TERM）も聞かない・ほかの字 = その字を誤りに出して 1 で終わる。行が尽きたら ok。
mkdir "$work/bin"
cat >"$work/bin/docker" <<'FAKE'
#!/usr/bin/env bash
echo "$*" >>"$FAKE_DIR/calls.txt"
step=$(sed -n "$(grep -c '' "$FAKE_DIR/calls.txt")p" "$FAKE_DIR/plan.txt")
case "${step:-ok}" in
  ok) echo "Status: Downloaded newer image" ;;
  hang) exec sleep 30 ;;
  stuck) trap '' TERM; exec sleep 30 ;;
  *) echo "$step" >&2; exit 1 ;;
esac
FAKE
chmod +x "$work/bin/docker"

d=sha256:$(printf 'a%.0s' $(seq 1 64))
a=public.ecr.aws/docker/library/rust:1-alpine@$d
m=mirror.gcr.io/library/rust@$d
g=ghcr.io/example/b@sha256:$(printf 'b%.0s' $(seq 1 64))
printf '# FROM public.ecr.aws/docker/library/old@sha256:%s\nFROM %s AS build\nRUN true\nFROM build AS again\nFROM scratch\nCOPY --from=build / /\n' "$(printf 'c%.0s' $(seq 1 64))" "$a" >"$work/Containerfile"
printf 'FROM --platform=linux/arm64 %s\n' "$g" >"$work/ghcr"
printf 'FROM %s AS build\nFROM %s\n' "$a" "$g" >"$work/two"
printf 'FROM scratch\n' >"$work/none"
printf 'FROM public.ecr.aws/docker/library/rust:1-alpine AS build\n' >"$work/nodigest"

limit='failed to copy: httpReadSeeker: failed open: unexpected status code https://public.ecr.aws/v2/docker/library/rust/manifests/sha256:0: 429 Too Many Requests - Server message: toomanyrequests: Data limit exceeded'
rate='toomanyrequests: Rate exceeded'
dns='failed to do request: Get "https://public.ecr.aws/v2/": dial tcp: lookup public.ecr.aws on 127.0.0.53:53: server misbehaving'
eof='Error response from daemon: Get "https://public.ecr.aws/v2/": EOF'

# $1 は場合の名、$2 は期待する exit、$3 は期待する docker pull の回数、$4 は出力に在るべき字（空なら見ない）、
# $5 は偽の docker の筋書き、$6 は旗の file に在るべき中身、残りは script の引数。
expect() {
  local name=$1 want=$2 pulls=$3 text=$4 plan=$5 args=$6 got=0 count
  shift 6
  printf '%s\n' "$plan" >"$work/plan.txt"
  : >"$work/calls.txt"
  printf 'old\n' >"$work/args.txt"
  PATH="$work/bin:$PATH" FAKE_DIR="$work" PULL_IMAGE_WAIT=1 PULL_IMAGE_MAX_WAIT=60 PULL_IMAGE_TRY_SECONDS=2 PULL_IMAGE_TOTAL_SECONDS="${total:-20}" \
    "$script" "$@" >"$work/out.txt" 2>&1 || got=$?
  count=$(grep -c '' "$work/calls.txt" || true)
  if [ "$got" = "$want" ] && [ "$count" = "$pulls" ] && { [ -z "$text" ] || grep -qF -- "$text" "$work/out.txt"; } &&
    { [ "$args" = - ] || [ "$(cat "$work/args.txt")" = "$args" ]; }; then
    echo "ok: ${name}（exit ${got}・取りは ${count} 回）"
  else
    echo "NG: ${name}: exit ${got}・取りは ${count} 回・旗「$(cat "$work/args.txt" 2>/dev/null)」（期待は exit ${want}・${pulls} 回・「${text}」の字・旗「${args}」）" >&2
    sed 's/^/  /' "$work/out.txt" >&2
    fail=1
  fi
}
# 打たれた取りが、期待の順の物か。
calls() {
  if [ "$(cat "$work/calls.txt")" != "$1" ]; then
    echo "NG: $2" >&2
    cat "$work/calls.txt" >&2
    fail=1
  fi
}

expect "FROM の image を 1 度取り、旗の file を空にする" 0 1 "取った: $a" ok "" "$work/Containerfile" "$work/args.txt"
calls "pull --quiet $a" "取った image が、FROM に書いた物と違う（注の行・前の段の名・scratch は取らない）"
expect "--platform の付いた FROM も取る" 0 1 "" ok "" "$work/ghcr" "$work/args.txt"
calls "pull --quiet $g" "--platform の後ろの image を取っていない"
expect "DNS が引けずに落ちたら、同じ置き場で取り直す" 0 2 "::warning::" "$dns" "" "$work/Containerfile" "$work/args.txt"
expect "答えずに止まったら、切って取り直す" 0 2 "2 秒で終わらないので切った" hang "" "$work/Containerfile" "$work/args.txt"
expect "終われの合図を聞かなくても、切って取り直す" 0 2 "2 秒で終わらないので切った" stuck "" "$work/Containerfile" "$work/args.txt"
expect "1 秒に 1 回の上限の断りは、同じ置き場で待って取り直す" 0 2 "::warning::" "$rate" "" "$work/Containerfile" "$work/args.txt"
calls "pull --quiet $a
pull --quiet $a" "1 秒に 1 回の上限の断りで、予備に替えた"
# 月の上限は、同じ runner では待っても直らないので、待たずに予備へ替え、build に差し替えの旗を渡す。
expect "月の上限（Data limit exceeded）で断られたら、予備から取り、差し替えの旗を書く" 0 2 "Data limit exceeded" "$limit" \
  "--build-context=$a=docker-image://$m" "$work/Containerfile" "$work/args.txt"
calls "pull --quiet $a
pull --quiet $m" "月の上限の後に、予備の置き場から同じ digest を取っていない"
if grep -qF '秒待って取り直す' "$work/out.txt"; then
  echo "NG: 月の上限で、予備へ替える前に待った" >&2
  fail=1
fi
expect "予備が切れても、予備で取り直す" 0 3 "::warning::" "$limit
$eof" "--build-context=$a=docker-image://$m" "$work/Containerfile" "$work/args.txt"
expect "予備も上限で断れば落ちる" 1 2 "::error::" "$limit
$limit" - "$work/Containerfile" "$work/args.txt"
expect "予備の無い置き場が上限で断れば、すぐ落ちる" 1 1 "予備の置き場の無い image" "$limit" "" "$work/ghcr" "$work/args.txt"
# 待ちは 1 秒・2 秒。2 つ目の待ちで長さ（3 秒）に届くが、あきらめずに、その終わりでもう 1 度取る。予備も同じ。
total=3 expect "長さを使い切っても取れなければ、落ちる前に予備から取る" 0 4 "落ちる前に、同じ digest を $m から取る" "$eof
$eof
$eof" "--build-context=$a=docker-image://$m" "$work/Containerfile" "$work/args.txt"
calls "pull --quiet $a
pull --quiet $a
pull --quiet $a
pull --quiet $m" "長さを使い切った後に、予備から取っていない"
total=3 expect "予備でも長さを使い切れば落ちる" 1 6 "::error::予備の $m も取れなかった" "$eof
$eof
$eof
$eof
$eof
$eof" - "$work/Containerfile" "$work/args.txt"
total=3 expect "予備の無い置き場は、長さを使い切れば落ちる" 1 3 "予備の置き場の無い image" "$eof
$eof
$eof" - "$work/ghcr" "$work/args.txt"
# 長さは FROM の image みなで分け合う。1 つ目を取るのに長さ（3 秒）を使い切ったら、2 つ目は 1 度落ちたら取り直さない。
total=3 expect "長さは image みなで分け合い、使い切った後の image は取り直さない" 1 4 "予備の置き場の無い image" "$eof
$eof
ok
$eof" - "$work/two" "$work/args.txt"
expect "login が断られたら、すぐ落ちる" 1 1 "login を断った" "unauthorized: incorrect username or password" - "$work/Containerfile" "$work/args.txt"
expect "digest の物が無ければ、すぐ落ちる" 1 1 "::error::" "Error response from daemon: manifest unknown" - "$work/Containerfile" "$work/args.txt"
expect "予備に digest の物が無ければ、予備が持っていないと分けて出し、すぐ落ちる" 1 2 "::error::予備の $m が、この digest を持っていない" "$limit
Error response from daemon: manifest unknown" - "$work/Containerfile" "$work/args.txt"
expect "その CPU の image が無ければ、すぐ落ちる" 1 1 "::error::" "no matching manifest for linux/arm64/v8 in the manifest list entries" - "$work/Containerfile" "$work/args.txt"
expect "取った物が digest と違えば、すぐ落ちる" 1 1 "::error::" "manifest verification failed for digest sha256:0" - "$work/Containerfile" "$work/args.txt"
# 何も取らないまま通ると、後の docker build が取り直しの無い取りに戻る。
expect "digest の付いた FROM の無い file は断る" 1 0 "NG: " ok - "$work/none" "$work/args.txt"
expect "digest の無い FROM は断る" 1 0 "NG: " ok - "$work/nodigest" "$work/args.txt"
expect "在らない file は断る" 1 0 "NG: " ok - "$work/no-such-file" "$work/args.txt"
expect "引数が足りなければ断る" 2 0 "使い方" ok - "$work/Containerfile"

if [ "$fail" -ne 0 ]; then
  echo "pull-base-image.sh の試験に落ちた" >&2
  exit 1
fi
echo "pull-base-image.sh の試験: 通った"
