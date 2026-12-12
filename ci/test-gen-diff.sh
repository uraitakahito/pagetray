#!/usr/bin/env bash
# ci/gen.sh --diff の試験: 定義を壊す形に変えると exit 1 になり、変えなければ通るか、を見る（AI-70）。
# 壊す変わりは 3 つ: 必須の項目を足す・項目の型を替える・操作を外す。それぞれ smithy diff の事の名（AddedRequiredMember など）が出るかも見る。
# 壊しても、版の大きい数を上げていれば通すか（わざと入れる壊す変わり）、小さい数だけなら止めるかも見る。
# castlist から取った定義（model/castlist/）は、ai.castlist の項目の並べ替え（ChangedMemberOrder）だけを通し、ほかは止めるかも見る（t-9j3q）。
# CASTLIST_TAG を上げた時は、castlist の定義の差を比べず（ai.castlist の型の替えも通す）、自分の定義が use する ai.common の形と、
# それが参照する形の中身が替わった時だけ止めるかも見る（t-2gjz）。
# repo を一時の folder に clone し、今の ci/gen.sh・model/・Cargo.toml を写して commit し、今の版の release の tag を打ってから
# （比べる相手を今の定義にする。本物の tag の定義が今と違っても試験は揺れない）、定義を書き替えて流す。
# repo の中の物は変えない。Smithy の CLI と jar は ci/gen.sh の cache を使う（CI では job model の cache）。
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
# macOS の bash 3.2 は、set -u の誤り（未定義の変数）で止まると、EXIT の trap を持つ script を 0 で終わらせる
# （trap の $? も 0）。落ちたのに通ったと見えないよう、finish で終えた時のほかは 0 を 1 に替える（ci/gen.sh と同じ形。t-4qug）。
finished=false
finish() {
  finished=true
  exit 0
}
trap 'status=$?; rm -rf "$work"; if [ "$status" = 0 ] && ! $finished; then echo "NG: 途中で止まった（上の誤りを見る）" >&2; exit 1; fi' EXIT
# repo ごとに違う所: 書き替える定義の file と、壊す変わり 3 つの書き替え（perl の s///。1 つ目に当たった所だけ替える）。
model=model/model/pagetray.smithy
add_required='s/(\noperation GetHealth \{\n    input := \{)\}/$1\n        \@required\n        addedForTest: String\n    }/'
change_type='s/(\n        status): String\n/$1: Integer\n/'
remove_operation='s/(\n    operations: \[\n        GetHealth\n)        \w+\n/$1/'
# castlist から取った定義の書き替え。model/castlist/ は gen.sh が digest で見るので、今の側でなく tag の側を書き替える
# （並べ替えと型の替えは、どちらの側を書き替えても同じ事が出る）。ai.castlist の並べ替えは model/model/diff-suppressions.smithy で外す。
castlist_model=model/castlist/sessions.smithy
common_model=model/castlist/common.smithy
castlist_reorder='s/(\nstructure SessionRow \{\n)(    \@required\n    id: SessionId\n)\n(    \@required\n    name: String\n)/$1$3\n$2/'
castlist_change_type='s/(\nstructure SessionRow \{\n(?:.*\n)*?    name): String\n/$1: Integer\n/'
common_reorder='s/(\nstructure SessionSummary \{\n)(    \@required\n    id: SessionId\n)\n((?:    \/\/\/.*\n)*    \@required\n    name: String\n)/$1$3\n$2/'
# tag の側の CASTLIST_TAG を前の版にする（CASTLIST_TAG を上げた PR の形）。
gen_script=ci/gen.sh
castlist_tag_down='s/\nCASTLIST_TAG=v\K[0-9.]+\n/0.0.1\n/'
# 参照される形（SessionSummary の kind の型）の中身を替える（字の比べだけを見る。替え方は何でもよい）。
common_kind_pattern='s/(\n\@pattern\("\^\(ai\|human)(\)\$"\)\nstring SessionKind\n)/$1|robot$2/'
# 参照される形の trait の行と形の行の間に空の行を入れる（中身は替えない。trait を拾い、空の行では止めないかを見る。t-4qug）。
common_kind_blank='s/(\n\@pattern\("\^\(ai\|human\)\$"\)\n)(string SessionKind\n)/$1\n$2/'

ng() {
  echo "NG: $*" >&2
  exit 1
}

# 試すたびに、今の repo の写しを作り直し、今の定義に今の版の tag を打つ（版の後ろの - からは除く。gen.sh は - の付く tag を選ばない）。
# 書き替えと file の組（$1・$2、$3・$4、…）を渡すと、tag の側の file だけを書き替え、tag を打った後に今の物へ戻す。
fresh() {
  local version i
  rm -rf "$work/repo"
  git clone --quiet "$root" "$work/repo"
  rm -rf "$work/repo/model"
  (cd "$root" && tar -c --exclude model/build ci/gen.sh model Cargo.toml) | tar -x -C "$work/repo"
  version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$work/repo/Cargo.toml" | head -1)
  [ -n "$version" ] || ng "Cargo.toml に version の行が無い"
  for ((i = 1; i < $#; i += 2)); do edit "${!i}" "${@:i+1:1}"; done
  git -C "$work/repo" add ci/gen.sh model Cargo.toml
  git -C "$work/repo" -c user.name=test -c user.email=test@example.invalid commit --quiet --no-verify --allow-empty -m "今の定義"
  git -C "$work/repo" tag -f "v${version%%-*}" >/dev/null
  for ((i = 2; i <= $#; i += 2)); do cp "$root/${!i}" "$work/repo/${!i}"; done
}

# 定義の file（$2。既定は $model）を perl の置き換え（1 つ）で書き替える。当たらなければ試験の誤り。
edit() {
  local file="$work/repo/${2:-$model}"
  cp "$file" "$work/before"
  perl -0pi -e "$1" "$file"
  ! cmp -s "$work/before" "$file" || ng "試験の書き替えが定義に当たらない: $1"
}

# 版の大きい数を上げる（1.0.0 からは 1 つ目の数、0.x の間は 2 つ目の数）。
bump_major() {
  local manifest="$work/repo/Cargo.toml" version major minor next
  version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$manifest" | head -1)
  IFS=. read -r major minor _ <<<"${version%%-*}"
  if [ "$major" = 0 ]; then next="0.$((minor + 1)).0"; else next="$((major + 1)).0.0"; fi
  perl -0pi -e "s/\\nversion = \"\\Q$version\\E\"\\n/\\nversion = \"$next\"\\n/" "$manifest"
  grep -qx "version = \"$next\"" "$manifest" || ng "試験の版の上げが Cargo.toml に当たらない"
}

# 版の小さい数（1 つ目の数でも 0.x の 2 つ目の数でもない、3 つ目の数）を上げる。
bump_patch() {
  local manifest="$work/repo/Cargo.toml" version major minor patch next
  version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$manifest" | head -1)
  IFS=. read -r major minor patch <<<"${version%%-*}"
  next="$major.$minor.$((patch + 1))"
  perl -0pi -e "s/\\nversion = \"\\Q$version\\E\"\\n/\\nversion = \"$next\"\\n/" "$manifest"
  grep -qx "version = \"$next\"" "$manifest" || ng "試験の版の上げが Cargo.toml に当たらない"
}

# 名: 書き替え（空なら書き替えない）: 版を上げるか（major・patch か空）: 待つ終わりのコード: 出るはずの字
# : tag の側を書き替える file（空なら今の側の $model を書き替える）: tag の側をさらに書き替える組（書き替え・file）…
run_case() {
  local name=$1 subst=$2 bump=$3 want=$4 expect=$5 tag_file=${6:-} code
  if [ -n "$tag_file" ]; then
    fresh "$subst" "$tag_file" "${@:7}"
  else
    fresh
    [ -z "$subst" ] || edit "$subst"
  fi
  case "$bump" in
    major) bump_major ;;
    patch) bump_patch ;;
  esac
  set +e
  "$work/repo/ci/gen.sh" --diff >"$work/out" 2>&1
  code=$?
  set -e
  if [ "$code" != "$want" ] || ! grep -q -- "$expect" "$work/out"; then
    cat "$work/out" >&2
    ng "ci/gen.sh --diff が「${name}」を見分けなかった（終わりのコード ${code}。${want} のはず。「${expect}」が出るはず）"
  fi
  echo "ok: ${name}（終わりのコード ${code}）"
}

run_case "定義を変えない" "" "" 0 "壊す形に変わっていない"
run_case "必須の項目を足す" "$add_required" "" 1 AddedRequiredMember
run_case "項目の型を替える" "$change_type" "" 1 ChangedMemberTarget
run_case "操作を外す" "$remove_operation" "" 1 RemovedOperationBinding
run_case "操作を外し、版の大きい数を上げる" "$remove_operation" major 0 "版の大きい数を上げた"
run_case "操作を外し、版の小さい数だけを上げる" "$remove_operation" patch 1 RemovedOperationBinding
run_case "ai.castlist の項目を並べ替える" "$castlist_reorder" "" 0 "壊す形に変わっていない" "$castlist_model"
run_case "ai.castlist の項目の型を替える" "$castlist_change_type" "" 1 ChangedMemberTarget "$castlist_model"
run_case "ai.common の項目を並べ替える" "$common_reorder" "" 1 ChangedMemberOrder "$common_model"
run_case "CASTLIST_TAG を上げ、ai.castlist の項目の型を替える" "$castlist_change_type" "" 0 "置き換えて比べる" "$castlist_model" "$castlist_tag_down" "$gen_script"
run_case "CASTLIST_TAG を上げ、use する ai.common の形の中身を替える" "$common_reorder" "" 1 "ai.common#SessionSummary" "$common_model" "$castlist_tag_down" "$gen_script"
run_case "CASTLIST_TAG を上げ、use する形が参照する ai.common の形の中身を替える" "$common_kind_pattern" "" 1 "ai.common#SessionKind" "$common_model" "$castlist_tag_down" "$gen_script"
run_case "CASTLIST_TAG を上げ、use する形が参照する ai.common の形の trait の後に空の行を入れる" "$common_kind_blank" "" 0 "置き換えて比べる" "$common_model" "$castlist_tag_down" "$gen_script"
echo "ci/gen.sh --diff は、壊す変わり 3 つを止め、変えない定義と版の大きい数を上げた壊す変わりを通し、小さい数だけを上げた壊す変わりを止めた"
echo "castlist から取った定義は、ai.castlist の項目の並べ替えだけを通し、ai.castlist の型の替えと ai.common の並べ替えを止めた"
echo "CASTLIST_TAG を上げた時は、castlist の定義の差を比べず、use する ai.common の形（と参照する形）の中身の替わりを止め、trait の後の空の行では止めなかった"
finish
