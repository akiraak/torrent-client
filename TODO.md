# TODO

- [ ] torrent のダウンロード アプリを作る [plan](docs/plans/build-torrent-client.md)
  - 発端: 2026-12-09、利用者。Arm64 の Windows で、x64 版の qBittorrent（エミュレーション）が torrent の追加やダウンロードの完了のあとに固まり、直せなかった
  - 決定（2026-12-09、利用者）: qBittorrent を直すのはやめ、自前のアプリにする
  - 2026-12-09 の調査: 通信は既存のライブラリに任せ、画面とブラウザーからの受け渡しを作る形なら作れる（このときの案は WSL の `python3-libtorrent` とブラウザーの画面。2026-12-12 の設計で、Tauri + librqbit の Windows の exe に変えた）
  - 2026-12-12: 別のプロジェクトの TODO から、このリポジトリに移した
  - 残っているもの: qBittorrent の本体と、`HKCU` の `AppCompatFlags\Layers` の `qbittorrent.exe` = `~ ARM64SAFEEMULATION`（効かなかった設定）。アプリができたら、関連付けの置き換えと合わせて片付ける
  - 2026-12-12: Step 1（作りを決める）が完了。Tauri + librqbit の、Windows の Arm64 の exe にする。設計は [design-app.md](docs/plans/design-app.md)
  - [~] Step 2: Tauri + librqbit の exe を作る
    - 2026-12-12: 本体（`src-tauri/`）と画面（`ui/`）を書いた。WSL からのビルド（`scripts/build.sh`）、エンジンの試験（`cargo test`、同じ PC の中だけでやりとりする）が通る。Windows の Arm64 で、窓が出ること、窓を閉じてもプロセスが残ること、VLC の自動検出を確かめた
    - [ ] Windows の実機で、行のある状態の画面と操作（追加・一時停止/再開・再生・ファイルの選択・保存先を開く・削除・設定・トレイのメニュー）を一通り確かめる（確かめたのは、空の一覧の画面まで）
  - [ ] Step 3: `magnet:` と `.torrent` の関連付けを、アプリが `HKCU` に登録する。動いているアプリへ引数を渡す（exe は 1 つだけ動かす）
  - [ ] Step 4: Ubuntu の ISO で通して確かめ、qBittorrent と残った設定を片付ける
