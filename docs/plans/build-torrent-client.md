# torrent のダウンロード アプリを作る

2026-12-09 に調べ、2026-12-12 にこのリポジトリへ移した。

**2026-12-12 の設計（[design-app.md](design-app.md)）で、作りを変えた: Tauri + librqbit の、Windows の Arm64 でそのまま動く exe にする。** 下の「結論」「作るとしたら（案）」「気を付ける点」の、WSL の常駐・`python3-libtorrent`・ブラウザーの画面の話は 2026-12-09 の時点の案で、そのまま残してある。Step は設計に合わせて直した。

## 目的・背景

2026-12-09、利用者の依頼。Arm64 の Windows の PC で、qBittorrent 5.3.1（x64 版、エミュレーション）が、torrent の追加やダウンロードの完了のあとに固まる。エミュレーションの設定を変えても直らなかった。Arm64 の Windows でそのまま動くクライアントが見当たらないので、自分で作る。

## 結論

**作れる。ただし、BitTorrent の通信そのものは既存のライブラリに任せ、作るのは「操作の画面」と「ブラウザーからの受け渡し」だけにする。** 動かす場所は、その PC の WSL（aarch64 の Linux）。ここならエミュレーションを通らない。

通信の部分（ピアとのやりとり、DHT、uTP、暗号化、magnet からの情報の取得、ピースの検査）を一から書くのは、量が多く、相手のクライアントとの相性の不具合を自分で抱えることになるので勧めない。

## 調べたこと（2026-12-09）

通信を任せる候補。

| 候補 | Arm64 の PC で動くか | 向き |
|---|---|---|
| libtorrent（rasterbar）の Python バインディング | WSL: apt に `python3-libtorrent` 2.0.12 がある（`sudo apt install` が 1 回要る）。PyPI の wheel は Linux aarch64 用が Python 3.10〜3.12 までで、WSL の 3.14 用は無い。Windows の Arm64 用は無い | qBittorrent と同じエンジン。実績がいちばんある。Python から 1 つのプロセスで扱える |
| rqbit / librqbit（Rust） | WSL: 公式の `rqbit-linux-arm64` がある（9.1.0、2026-10-29）。Windows 用は x64 だけ | HTTP API と Web UI を持つ常駐の形で配られている。画面だけ自分で作るなら、いちばん手数が少ない |
| anacrolix/torrent（Go） | Go が入っていない。入れれば Linux でも Windows の Arm64 でもビルドできる | Windows でそのまま動く 1 個の exe にしたいときの候補 |
| WebTorrent（Node） | Node 22 はある | ふつうの torrent も扱えるが、長く動かすクライアントとしての実績は上の 2 つより少ない |

作らずに済ませる選択肢もある。

- **qbittorrent-nox**（画面なしの qBittorrent。ブラウザーから操作する）が WSL の apt にある（5.1.4、Arm64 でそのまま動く）。`sudo apt install` だけで、いまの qBittorrent とほぼ同じ画面がブラウザーで使える
- Transmission 4.1.5 は Windows の Arm64 版が無い（x64 / x86 だけ）。WSL には `transmission-daemon` 4.1.1 がある
- qBittorrent の Windows Arm64 版は、公式には無い（有志のビルドだけ）

## 作るとしたら（案）

- **エンジン**: `python3-libtorrent`。本体は Python の標準ライブラリ + libtorrent だけで書く
- **常駐**: WSL の systemd のユーザー ユニット。`127.0.0.1` だけで待つ
- **画面**: ブラウザーで開く 1 ページ。追加（magnet の貼り付け、`.torrent` のファイル）、一覧（進み具合、速度、残り時間）、一時停止、削除、完了したら止める（シードしない / 比率で止める）の設定
- **ブラウザーからの受け渡し**: Windows に `magnet:` と `.torrent` の関連付けを登録し、小さなスクリプトが WSL の常駐へ渡す。いま qBittorrent が持っている関連付けを置き換える
- **保存先**: Windows のユーザーの「ダウンロード」（WSL からは `/mnt/c/...`）。設定で変えられるようにする

見込み: 追加・一覧・一時停止・削除・完了の通知までの最小の形で、Python 300〜500 行と画面 1 ページ。Step に分けて 1〜2 回の作業。

## 気を付ける点

- **`/mnt/c` への書き込みは WSL の中のディスクより遅い**。動画 1 本くらいなら困らないはずだが、実測する。遅ければ WSL の中に落として、完了したら移す
- **外からの接続は受けない形になる**。WSL（mirrored）へ外から入る通信は Hyper-V のファイアウォールが止める。いまの qBittorrent も UPnP が失敗していて（`no router found`）同じ状態なので、速度は変わらない見込み
- WSL が止まっている間は動かない。スリープ中に止まるのは qBittorrent と同じ
- 完了を知らせる方法（Windows の通知を出すか、画面に出すだけか）は作るときに決める
- libtorrent は apt の版（2.0.12）に固定される。セキュリティーの更新は Ubuntu の更新で入る

## 影響範囲

- 調査は読み取りだけ（`apt-cache`、GitHub と PyPI の公開情報）。何も入れていない
- 作る場合: WSL に `python3-libtorrent`（sudo は利用者）、systemd のユーザー ユニット、Windows の `HKCU` の関連付け

## テスト方針

- 配布が合法な大きめの torrent（Ubuntu の ISO）で、magnet と `.torrent` の両方から追加し、完了まで通す。SHA256 を公式の値と照らす
- ブラウザーのリンクから追加できること、WSL を起動し直しても続きから再開すること

## Step

**決定（2026-12-09、利用者）: 自前で実装する。qBittorrent を直すのはやめた。**

1. 作りを決める（[design-app.md](design-app.md)）
2. Tauri + librqbit の exe を作る。まず、WSL からビルドした最小の exe が Windows の Arm64 で動くのを確かめ、続けて、追加・一覧・一時停止/再開・削除・ファイルの選択・保存先を開く・設定・トレイを作る
3. `magnet:` と `.torrent` の関連付けを、アプリが `HKCU` に登録する。動いているアプリへ引数を渡す
4. Ubuntu の ISO で通して確かめ、qBittorrent と、残った設定（`HKCU` の `AppCompatFlags\Layers` の `qbittorrent.exe` = `~ ARM64SAFEEMULATION`）を片付ける
