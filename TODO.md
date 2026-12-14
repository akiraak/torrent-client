# TODO

- [ ] torrent のダウンロード アプリを作る [plan](docs/plans/build-torrent-client.md)
  - 発端: 2026-12-09、利用者。Arm64 の Windows で、x64 版の qBittorrent（エミュレーション）が torrent の追加やダウンロードの完了のあとに固まり、直せなかった
  - 決定（2026-12-09、利用者）: qBittorrent を直すのはやめ、自前のアプリにする
  - 2026-12-09 の調査: 通信は既存のライブラリに任せ、画面とブラウザーからの受け渡しを作る形なら作れる（このときの案は WSL の `python3-libtorrent` とブラウザーの画面。2026-12-12 の設計で、Tauri + librqbit の Windows の exe に変えた）
  - 2026-12-12: 別のプロジェクトの TODO から、このリポジトリに移した
  - 2026-12-12: Step 1（作りを決める）が完了。Tauri + librqbit の、Windows の Arm64 の exe にする。設計は [design-app.md](docs/plans/design-app.md)
  - 2026-12-13: Step 2（Tauri + librqbit の exe を作る）が完了
  - 2026-12-13: Step 3（関連付けと、動いているアプリへの受け渡し）が完了。利用者が実機で問題ないと確かめた
  - [~] インストーラーを作る（2026-12-13、利用者が追加。決定と作りは、設計のプランの「インストーラー」）
    - 2026-12-13: `installer/torrent-client.nsi` と、アプリの `--quit` / `--register` / `--unregister` を書いた。`scripts/build.sh` で `torrent-client-setup.exe` ができる
    - 2026-12-13: GitHub のリリース v0.1.0（プレリリース）にインストーラーを載せた。利用者が実機で入れた。アプリ、アンインストーラー、スタート メニューのショートカット、`Uninstall` の登録、関連付けができ、入れたほうのアプリが動いているのを確かめた
    - 2026-12-13: 利用者が 0.2.0 のインストーラーで入れ直し、問題ないと確かめた（上書きでの入れ直し）
    - [ ] アンインストールを、実機で確かめる
    - 2026-12-13: GitHub のリリース v0.2.0（通常のリリース）にインストーラーを載せた
  - 2026-12-13: Step 4（通しの確認と、qBittorrent の片付け）が完了
  - 2026-12-13: 画面にデザインを入れた（構成は表、色は黒に近い地と琥珀色）。版は 0.2.0。プランは [design-ui.md](docs/plans/archive/design-ui.md)
