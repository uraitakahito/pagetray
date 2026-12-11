#!/usr/bin/env bash
# release に付ける CLI の tar に入れる許しの文を、<folder> に作って確かめる。ci/pack-cli.sh が tar を作る前に呼ぶ。
# CI の job `cli`（Linux）も、tar は作らずにこれだけを流す（一覧は --target で macOS の arm64 の分を作るので、どの OS で作っても同じ）。
#   pagetray.third-party.txt   第三者の crate の一覧（cargo-about が Cargo.lock から作る。PATH に cargo-about が要る。
#                                    CI は ci.yml・release.yml の版と digest で入れる）
#   rust-std-COPYRIGHT.html          Rust の std とその依存（toolchain の COPYRIGHT-library.html）
#   third-party-holders.txt          LICENSE も authors も持たない crate の著作権の行（ci/check-licenses.sh が見る）
# macOS の binary は musl を入れない（OS の libSystem につながる）ので、musl の COPYRIGHT は入れない。
# 使い方: ci/about-cli.sh <folder>
set -euo pipefail

dir=${1:?使い方: ci/about-cli.sh <folder>}
here=$(cd "$(dirname "$0")" && pwd)

mkdir -p "$dir"
(cd "$here/.." && cargo fetch --locked && cargo about generate --frozen --fail -m crates/cli/Cargo.toml \
  --target aarch64-apple-darwin -o "$dir/pagetray.third-party.txt" about.hbs)
# rust-toolchain.toml の toolchain の物を取るため、repo の folder で rustc を引く（打った所の toolchain でなく）。
cp "$(cd "$here/.." && rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$dir/rust-std-COPYRIGHT.html"
cp "$here/../licenses/third-party-holders.txt" "$dir/third-party-holders.txt"
"$here/check-licenses.sh" "$dir"
