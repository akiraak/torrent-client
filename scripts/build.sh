#!/usr/bin/env bash
# WSL から、Windows 向けの exe と、インストーラーをビルドする。既定は Arm64 向け。
#
#   scripts/build.sh            ビルドだけ
#   scripts/build.sh <写し先>   ビルドして、インストーラーを写し先のフォルダーに写す（WSL から見たパス）
#
# x64 の Windows 向けに作るときは、環境変数でビルド先を渡す:
#   TORRENT_CLIENT_TARGET=x86_64-pc-windows-msvc scripts/build.sh
#
# できるもの（どちらも src-tauri/target/<ビルド先>/release/ の下）:
#   torrent-client.exe          アプリの本体
#   torrent-client-setup.exe    インストーラー（NSIS。`makensis` が要る: apt の nsis）
#
# 写し先は PC ごとの値なので、ここには書かない。引数か、環境変数 TORRENT_CLIENT_DEST で渡す。
# インストーラーは、動いているアプリを自分で終わらせてから上書きする。
set -euo pipefail

cd "$(dirname "$0")/../src-tauri"
export PATH="$HOME/.cargo/bin:$PATH"

target="${TORRENT_CLIENT_TARGET:-aarch64-pc-windows-msvc}"
# 配る exe に、ビルドした PC のパス（ホームのフォルダー）を残さない
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~"
cargo xwin build --release --target "$target"
exe="target/$target/release/torrent-client.exe"
echo "できた: src-tauri/$exe"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
setup="target/$target/release/torrent-client-setup.exe"
makensis -V2 -DVERSION="$version" -DEXE="$PWD/$exe" -DOUT="$PWD/$setup" ../installer/torrent-client.nsi
echo "できた: src-tauri/$setup"

dest="${1:-${TORRENT_CLIENT_DEST:-}}"
if [ -n "$dest" ]; then
  mkdir -p "$dest"
  cp "$setup" "$dest/"
  echo "写した: $dest/torrent-client-setup.exe"
fi
