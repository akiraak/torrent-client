# torrent-client

Arm64 の Windows の PC で使う、自分用の BitTorrent のダウンロード アプリ。何を落として、まだ削除していないかが、一覧を見ればわかるようにする。

Windows の Arm64 でそのまま動く exe が 1 個。Tauri 2 の本体（Rust）に librqbit を組み込み、画面は素の HTML/CSS/JS で書く。ビルドは WSL から行う。

いまは設計まで（[設計](docs/plans/design-app.md)、[全体のプラン](docs/plans/build-torrent-client.md)）。コードは、これから書く。
