#!/usr/bin/env bash
# WSL から、Windows の Arm64 向けの exe をビルドする。
#
#   scripts/build.sh            ビルドだけ
#   scripts/build.sh <写し先>   ビルドして、exe を写し先のフォルダーに写す（WSL から見たパス）
#
# 写し先は PC ごとの値なので、ここには書かない。引数か、環境変数 TORRENT_CLIENT_DEST で渡す。
# 動いている exe は上書きできないので、先にトレイの「終了」で止めておく。
set -euo pipefail

cd "$(dirname "$0")/../src-tauri"
export PATH="$HOME/.cargo/bin:$PATH"

target=aarch64-pc-windows-msvc
cargo xwin build --release --target "$target"
exe="target/$target/release/torrent-client.exe"
echo "できた: src-tauri/$exe"

dest="${1:-${TORRENT_CLIENT_DEST:-}}"
if [ -n "$dest" ]; then
  mkdir -p "$dest"
  cp "$exe" "$dest/"
  echo "写した: $dest/torrent-client.exe"
fi
