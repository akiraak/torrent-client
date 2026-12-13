# torrent-client

Arm64 の Windows の PC で使う、自分用の BitTorrent のダウンロード アプリ。何を落として、まだ削除していないかが、一覧を見ればわかるようにする。

Windows の Arm64 でそのまま動く exe が 1 個。Tauri 2 の本体（Rust）に librqbit を組み込み、画面は素の HTML/CSS/JS で書く。

- `src-tauri/`: 本体（Rust）
- `ui/`: 画面
- [設計](docs/plans/design-app.md)、[全体のプラン](docs/plans/build-torrent-client.md)

いまできること: 追加（magnet、`.torrent`）、一覧、一時停止 / 再開、再生、ファイルの選択、保存先を開く、削除、設定、トレイへの常駐。`magnet:` と `.torrent` の関連付けは、設定の画面の「登録」で、アプリが `HKCU` に書く（「解除」で消す）。

## ビルド

WSL（Linux）から、Windows の Arm64 向けにビルドする。要るもの: Rust（ビルド先 `aarch64-pc-windows-msvc`）、`cargo-xwin`、`clang`、`lld`、`llvm`（`llvm-rc`）。Tauri の CLI と Node は使わない。

```
scripts/build.sh              # ビルドだけ。できる exe は src-tauri/target/aarch64-pc-windows-msvc/release/
scripts/build.sh <写し先>     # ビルドして、exe を写し先のフォルダーに写す
```

## 試験

```
cd src-tauri && cargo test
```

エンジンの試験は、自分で作った小さな torrent を、同じ PC の中だけでやりとりする。外のネットワークには出ない。Linux の上で動かすので、Tauri の Linux 向けの部品（`webkit2gtk-4.1` など）が要る。
