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
    - 2026-12-13: Windows の実機で、行のある状態の画面と操作を確かめた（くわしくは設計のプランの「実機で確かめたこと」）
    - [ ] トレイのメニュー（開く・終了）を、Windows の実機で確かめる（外から押せないので、利用者が押す）
  - [~] Step 3: `magnet:` と `.torrent` の関連付けを、アプリが `HKCU` に登録する。動いているアプリへ引数を渡す（exe は 1 つだけ動かす）
    - 2026-12-13: 登録と解除（`src-tauri/src/assoc.rs`）、設定の画面のボタン、動いているアプリへの受け渡し（`tauri-plugin-single-instance`）を書いた。登録と解除は、試験の exe を Windows で動かして確かめた（`HKCU` の試験用の場所に書いて消す）。受け渡しは、2 つ目の exe を引数つきで開いて、1 つ目の一覧に出るのを確かめた
    - [ ] Windows の実機で、設定の「登録」を押し、ブラウザーの magnet のリンクと `.torrent` のファイルからアプリに渡ることを確かめる（利用者の `HKCU` に書くので、押すのは利用者）
  - [~] Step 4: Ubuntu の ISO で通して確かめ、qBittorrent と残った設定を片付ける
    - 2026-12-13: 通しの確認は済み（Debian の小さな ISO を使った。SHA256 が公式の値と一致）
    - [ ] qBittorrent の本体と、`HKCU` の `AppCompatFlags\Layers` の `qbittorrent.exe` の設定を片付ける（消してよいかは利用者が決める）
