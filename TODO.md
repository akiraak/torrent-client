# TODO

- [ ] torrent のダウンロード アプリを作る [plan](docs/plans/build-torrent-client.md)
  - 発端: 2026-12-09、利用者。Arm64 の Windows で、x64 版の qBittorrent（エミュレーション）が torrent の追加やダウンロードの完了のあとに固まり、直せなかった
  - 決定（2026-12-09、利用者）: qBittorrent を直すのはやめ、自前のアプリにする
  - 2026-12-09 の調査: 通信は既存のライブラリ（WSL の `python3-libtorrent`）に任せ、画面とブラウザーからの受け渡しを作る形なら作れる
  - 2026-12-12: 別のプロジェクトの TODO から、このリポジトリに移した
  - 残っているもの: qBittorrent の本体と、`HKCU` の `AppCompatFlags\Layers` の `qbittorrent.exe` = `~ ARM64SAFEEMULATION`（効かなかった設定）。アプリができたら、関連付けの置き換えと合わせて片付ける
  - [ ] Step 1: 作りを決める（エンジン、画面、完了の知らせ方、シードをどうするか）
  - [ ] Step 2: `python3-libtorrent` を入れ（sudo は利用者）、追加・一覧・一時停止・削除ができる常駐と画面を作る
  - [ ] Step 3: Windows の `magnet:` と `.torrent` の関連付けから、WSL の常駐へ渡す
  - [ ] Step 4: Ubuntu の ISO で通して確かめ、qBittorrent と残った設定を片付ける
