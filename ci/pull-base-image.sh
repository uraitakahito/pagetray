#!/usr/bin/env bash
# Containerfile の FROM に書いた基の image（<registry>/<名>@sha256:<digest>）を、docker build の前に runner に取る。
# 取り損ねたら取りだけをやり直し、ECR Public が送り元の IP の月の上限で断ったら（取り直しを使い切った時も）、同じ digest を予備の置き場から取る。
# 予備から取った時は、docker build に渡す旗（--build-context=<FROM の字>=docker-image://<予備の名>@<digest>）を <旗の file> に書く。
# 後の docker build は、取ってある物を使う（予備の時は、その旗で FROM を差し替える）。
#
# 訳（AI-123）: ECR Public は、login 無しの取りを送り元の IP ごとに月 500 GB までに限る（上げられない）。GitHub の runner は IP を
# 共用するので、ほかの人の取りで上限に届いた runner に当たると「429 toomanyrequests: Data limit exceeded」で落ちる。同じ runner では、
# 待っても取り直しても直らない（流し直して通るのは、別の IP の runner に当たった時）。だから、この断りは待たずに予備へ替える。
# 断りの字が出ない 429（本文の無い答え）や長い不調でも越えられるように、同じ置き場の取り直しを使い切った時も、落ちる前に予備から取る。
#   - 予備は mirror.gcr.io（Google の、Docker Hub の公式の image の写し。login 無しで取れる）。ECR Public の docker/library/<名> と
#     Docker Hub の library/<名> は同じ digest なので、digest で取れば中身は変わらない。docker/library の外の image は予備を持たない。
#   - Docker Hub を予備にしないのは、CI の runner の共用の login が断られると取れないから（AI-92）。
#   - mirror.gcr.io は写し（cache）なので、古い digest や、まだ写していない digest を持たないことがある。予備に無い時は、書き違いと分けて出す。
# 取り直しの決まりは callboard の ci/pull-image.sh（AI-90・AI-92）と同じ:
#   - 1 回の取りは PULL_IMAGE_TRY_SECONDS 秒で切る（止まったまま待たない。ふつうは 20 秒ほど）。
#   - 待ちは PULL_IMAGE_WAIT 秒から倍ずつ、PULL_IMAGE_MAX_WAIT 秒まで延ばす。始めから PULL_IMAGE_TOTAL_SECONDS 秒たつまで
#     取り直す（回数で切ると、DNS の誤りはすぐ返るので、数十秒で尽きる）。この長さは、初めの置き場の取りでは FROM の image みなで
#     分け合い（script の始めから数える）、予備の取りでは、予備に替えた時から数える。その終わりの 1 回も取れなければ、ECR Public の docker/library の
#     image は予備から取り、予備でも同じ長さで取れなければ落ちる。予備の無い image は、そこで落ちる。
#   - 在らない image・digest・CPU の違い（書き違い）と、取った物が digest と違う時は、待っても直らないので、やり直さずに落ちる。
#   - login の断り（incorrect username or password・too many failed login attempts）も、やり直さずに落ちる。
#   - 1 秒に 1 回の上限の断り（toomanyrequests: Rate exceeded）は、待てば越えられるので、同じ置き場で取り直す。
# 置き場を替えた時・やり直した時は warning を出す（通った回でも、起きたことが run の画面に残る）。
# 使い方: ci/pull-base-image.sh <Containerfile> <旗の file>
#   旗の file は、いつも作り直す（予備を使わなければ空）。docker build には、1 行を 1 つの引数として渡す:
#     ci/pull-base-image.sh Containerfile "$RUNNER_TEMP/base-image.args"
#     mapfile -t base < "$RUNNER_TEMP/base-image.args"
#     docker build "${base[@]}" … -f Containerfile .
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "使い方: ci/pull-base-image.sh <Containerfile> <旗の file>" >&2
  exit 2
fi
containerfile=$1
args_file=$2
try_seconds=${PULL_IMAGE_TRY_SECONDS:-120}
first_wait=${PULL_IMAGE_WAIT:-10}
max_wait=${PULL_IMAGE_MAX_WAIT:-60}
total_seconds=${PULL_IMAGE_TOTAL_SECONDS:-240}
ecr_library=public.ecr.aws/docker/library/
mirror_library=mirror.gcr.io/library/

# FROM の行の image を読む（注の行は読まない）。digest の無い FROM（scratch のほか）が在れば断る: 取り直しの無い取りが build に残る。
refs=()
froms=$(sed -nE 's/^[[:space:]]*[Ff][Rr][Oo][Mm][[:space:]]+(--platform=[^[:space:]]+[[:space:]]+)?([^[:space:]]+).*/\2/p' "$containerfile") || {
  echo "NG: $containerfile を読めない" >&2
  exit 1
}
while IFS= read -r ref; do
  [ -n "$ref" ] || continue
  [ "$ref" != scratch ] || continue
  # 前の段の名（FROM build など）は取らない。AS の名は小文字にそろえて比べる。
  if grep -qiE "^[[:space:]]*FROM[[:space:]].*[[:space:]]AS[[:space:]]+${ref}[[:space:]]*$" "$containerfile"; then continue; fi
  if ! [[ "$ref" =~ ^[a-z0-9.-]+\.[a-z]+/[A-Za-z0-9._/:-]+@sha256:[0-9a-f]{64}$ ]]; then
    echo "NG: $containerfile の FROM $ref に、置き場の名か digest が無い" >&2
    exit 1
  fi
  refs+=("$ref")
done <<<"$froms"
if [ ${#refs[@]} -eq 0 ]; then
  echo "NG: $containerfile に、digest の付いた FROM の image が無い" >&2
  exit 1
fi

: >"$args_file"
# 長さは、script の始めからの秒（base + SECONDS）で数える。予備に替える時は、SECONDS を 0 に戻し、それまでの秒を base に足す。
SECONDS=0
base=0
log=$(mktemp)
trap 'rm -f "$log"' EXIT

# 1 つの置き場から取る（$2 は、予備なら mirror。$3 は長さを数え始めた時の、script の始めからの秒）。
# 0 = 取れた・3 = 月の上限で断られた・4 = 長さを使い切っても取れなかった。
# login の断りと書き違いは、その場で落ちる。
pull() {
  local src=$1 kind=$2 start=$3 wait=$first_wait code why left spent
  while true; do
    code=0
    timeout -k 5 "$try_seconds" docker pull --quiet "$src" >"$log" 2>&1 || code=$?
    [ "$code" -ne 0 ] || return 0
    cat "$log" >&2
    if grep -qiE 'incorrect username or password|too many failed login attempts' "$log"; then
      echo "::error::$src の置き場が login を断った（待っても直らず、続けて取りに行くと断りが長引きうるので、やり直さない）"
      exit 1
    fi
    if grep -qiE 'manifest unknown|no matching manifest|not found|denied|repository does not exist|invalid reference|(manifest|layer|config) verification failed|unexpected commit digest' "$log"; then
      if [ "$kind" = mirror ]; then
        echo "::error::予備の $src が、この digest を持っていないか、digest と違う（予備は写しなので、古い digest やまだ写していない digest を持たないことがある。Rust の版を上げた時は docs/src/development.md の、元の image の確かめをする）"
        exit 1
      fi
      echo "::error::$src が置き場に無いか、取る許しが無いか、digest と違う（名か digest の書き違いなど。やり直さない）"
      exit 1
    fi
    if grep -qiE 'data limit exceeded' "$log"; then
      return 3
    fi
    why="誤りが返った"
    # 124 は timeout が切った印。TERM で終わらず KILL で切った時は 137。
    case "$code" in 124 | 137) why="${try_seconds} 秒で終わらないので切った" ;; esac
    spent=$((base + SECONDS - start))
    left=$((total_seconds - spent))
    if [ "$left" -le 0 ]; then
      echo "::warning::$src を取れないまま ${spent} 秒たった（終わりの回は、${why}）"
      return 4
    fi
    [ "$wait" -le "$max_wait" ] || wait=$max_wait
    [ "$wait" -le "$left" ] || wait=$left
    echo "::warning::$src を取り損ねた（${why}。始めから ${spent} 秒）。${wait} 秒待って取り直す"
    sleep "$wait"
    wait=$((wait * 2))
  done
}

for ref in "${refs[@]}"; do
  code=0
  pull "$ref" "" 0 || code=$?
  if [ "$code" -eq 0 ]; then
    echo "取った: $ref"
    continue
  fi
  # code は 3（月の上限）か 4（長さを使い切った）だけが来る。
  if [ "${ref#"$ecr_library"}" = "$ref" ]; then
    case "$code" in
      3) echo "::error::$ref の置き場が、送り元の IP の上限で断った（予備の置き場の無い image。流し直すと別の runner に当たる）" ;;
      *) echo "::error::$ref を取れなかった（予備の置き場の無い image）" ;;
    esac
    exit 1
  fi
  name=${ref#"$ecr_library"}
  digest=${name##*@}
  name=${name%@*}
  name=${name%%:*}
  mirror="${mirror_library}${name}@${digest}"
  case "$code" in
    3) echo "::warning::$ref を、ECR Public が送り元の IP の月の上限（Data limit exceeded）で断った。同じ digest を $mirror から取る" ;;
    *) echo "::warning::$ref を ECR Public から取れなかった。落ちる前に、同じ digest を $mirror から取る" ;;
  esac
  code=0
  base=$((base + SECONDS))
  SECONDS=0
  pull "$mirror" mirror "$base" || code=$?
  case "$code" in
    0) ;;
    3) echo "::error::予備の $mirror も、送り元の IP の上限で断った"; exit 1 ;;
    *) echo "::error::予備の $mirror も取れなかった"; exit 1 ;;
  esac
  echo "取った: ${mirror}（${ref} の代わり）"
  echo "--build-context=${ref}=docker-image://${mirror}" >>"$args_file"
done
