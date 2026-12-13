//! エンジンの試験。自分で作った小さな torrent を、同じ PC の中の 2 つのセッションの間でやりとりする。
//! 外のネットワークには出ない（DHT・トラッカー・LSD を切る）。

use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use librqbit::limits::LimitsConfig;
use librqbit::spawn_utils::BlockingSpawner;
use librqbit::{
    AddTorrent, AddTorrentOptions, CreateTorrentOptions, ListenerOptions, Session, SessionOptions,
    create_torrent,
};

use super::{AddSource, Engine, Row};

const MB: usize = 1024 * 1024;

fn offline_opts() -> SessionOptions {
    SessionOptions {
        dht: None,
        disable_trackers: true,
        disable_local_service_discovery: true,
        ..Default::default()
    }
}

/// 中身が決まった、でたらめに見えるバイト列。
fn fill(path: &Path, len: usize, seed: u8) {
    let mut x = seed as u32 + 1;
    let data: Vec<u8> = (0..len)
        .map(|_| {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            (x >> 24) as u8
        })
        .collect();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

/// 配る側。`dir/<name>/` のファイルから torrent を作って配り、torrent の中身と待ち受けの宛先を返す。
async fn seed(
    dir: &Path,
    name: &str,
    upload_bps: Option<u32>,
) -> (Arc<Session>, Vec<u8>, SocketAddr) {
    let mut opts = offline_opts();
    opts.listen = Some(ListenerOptions {
        listen_addr: "127.0.0.1:0".parse().unwrap(),
        ..Default::default()
    });
    opts.ratelimits = LimitsConfig {
        upload_bps: upload_bps.and_then(NonZeroU32::new),
        download_bps: None,
    };
    let session = Session::new_with_opts(dir.to_path_buf(), opts).await.unwrap();
    let content = dir.join(name);
    let torrent = create_torrent(
        &content,
        CreateTorrentOptions {
            name: Some(name),
            trackers: vec![],
            piece_length: Some(64 * 1024),
        },
        &BlockingSpawner::new(2),
    )
    .await
    .unwrap();
    let bytes = torrent.as_bytes().unwrap().to_vec();
    let handle = session
        .add_torrent(
            AddTorrent::from_bytes(bytes.clone()),
            Some(AddTorrentOptions {
                overwrite: true,
                // ファイルが 1 つの torrent は、そのファイルのあるフォルダーを指す
                output_folder: Some(
                    if content.is_dir() { &content } else { dir }
                        .to_string_lossy()
                        .into_owned(),
                ),
                ..Default::default()
            }),
        )
        .await
        .unwrap()
        .into_handle()
        .unwrap();
    handle.wait_until_completed().await.unwrap();
    let port = session.listen_addr().expect("配る側が待ち受けていない").port();
    (session, bytes, SocketAddr::from(([127, 0, 0, 1], port)))
}

async fn wait_for(engine: &Engine, what: &str, pred: impl Fn(&[Row]) -> bool) -> Vec<Row> {
    for _ in 0..300 {
        let rows = engine.list();
        if pred(&rows) {
            return rows;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("待っても成り立たなかった: {what}。いまの一覧: {:#?}", engine.list());
}

fn only(rows: &[Row]) -> &Row {
    assert_eq!(rows.len(), 1, "{rows:#?}");
    &rows[0]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn completes_pauses_and_survives_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let seed_dir = tmp.path().join("seed");
    fill(&seed_dir.join("pack/a.bin"), 2 * MB, 1);
    fill(&seed_dir.join("pack/b.bin"), MB, 2);
    let (_seeder, torrent, peer) = seed(&seed_dir, "pack", None).await;

    let data = tmp.path().join("data");
    let dl = tmp.path().join("dl");
    let engine = Engine::new(data.clone(), dl.clone(), offline_opts()).await.unwrap();
    engine.add("pack".into(), AddSource::Bytes(torrent), Some(vec![peer]));

    // 完了したら、項目は残り、一時停止になる
    let rows = wait_for(&engine, "完了", |r| {
        r.len() == 1 && r[0].state == "completed" && r[0].completed_at.is_some()
    })
    .await;
    let row = only(&rows).clone();
    assert_eq!(row.name, "pack");
    assert_eq!(row.total_bytes, 3 * MB as u64);
    assert_eq!(row.progress_bytes, 3 * MB as u64);
    assert!(row.completed_at.is_some());
    assert_eq!(row.file_count, 2);
    let handle = engine.handle(&row.key).unwrap();
    wait_for(&engine, "完了のあとの一時停止", |_| handle.is_paused()).await;

    // 落としたファイルは、配った側と同じ中身
    let folder = engine.output_folder(&row.key).unwrap();
    assert_eq!(folder, dl.join("pack"));
    for f in ["a.bin", "b.bin"] {
        assert_eq!(
            std::fs::read(folder.join(f)).unwrap(),
            std::fs::read(seed_dir.join("pack").join(f)).unwrap()
        );
    }
    // torrent の中の並びは、作ったときの順なので、並べ替えて比べる
    let mut paths = engine.selected_paths(&row.key).unwrap();
    paths.sort();
    assert_eq!(paths, vec![folder.join("a.bin"), folder.join("b.bin")]);

    // 終了して開き直しても、完了のまま一覧に残り、完了日も同じ
    drop(handle);
    engine.stop().await;
    drop(engine);
    let engine = Engine::new(data, dl.clone(), offline_opts()).await.unwrap();
    let rows = wait_for(&engine, "開き直したあとの完了", |r| {
        r.len() == 1 && r[0].state == "completed"
    })
    .await;
    assert_eq!(only(&rows).key, row.key);
    assert_eq!(only(&rows).completed_at, row.completed_at);

    // 外でファイルを消すと「見つからない」になる
    std::fs::remove_file(folder.join("b.bin")).unwrap();
    wait_for(&engine, "ファイルが見つからない", |r| r[0].state == "missing").await;

    // 削除（ファイルも消す）: 残っていたファイルもフォルダーも消え、一覧が空になる
    engine.remove(&row.key, false).await.unwrap();
    assert!(engine.list().is_empty());
    assert!(!folder.exists(), "フォルダーが残っている");
    assert!(dl.exists(), "保存先そのものは消さない");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn file_selection_after_add_and_keep_files_on_remove() {
    let tmp = tempfile::tempdir().unwrap();
    let seed_dir = tmp.path().join("seed");
    fill(&seed_dir.join("pack/a.bin"), 2 * MB, 3);
    fill(&seed_dir.join("pack/b.bin"), 2 * MB, 4);
    // ゆっくり配って、落としている途中で選び直せるようにする
    let (_seeder, torrent, peer) = seed(&seed_dir, "pack", Some(2 * MB as u32)).await;

    let dl = tmp.path().join("dl");
    let engine = Engine::new(tmp.path().join("data"), dl.clone(), offline_opts())
        .await
        .unwrap();
    engine.add("pack".into(), AddSource::Bytes(torrent), Some(vec![peer]));
    let rows = wait_for(&engine, "一覧に出る", |r| {
        r.len() == 1 && r[0].key.len() == 40 && r[0].state == "downloading"
    })
    .await;
    let key = only(&rows).key.clone();

    // 追加のあとで、1 つ目のファイルだけにする
    let files = engine.files(&key).unwrap();
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f.selected));
    let a = files.iter().find(|f| f.path == "a.bin").unwrap().index;
    let b = files.iter().find(|f| f.path == "b.bin").unwrap().index;
    engine.set_files(&key, vec![a]).await.unwrap();
    let rows = wait_for(&engine, "1 つ目だけで完了", |r| {
        r[0].state == "completed" && r[0].completed_at.is_some()
    })
    .await;
    assert_eq!(only(&rows).total_bytes, 2 * MB as u64);
    let files = engine.files(&key).unwrap();
    assert!(files[a].selected && !files[b].selected);
    assert_eq!(files[a].have_bytes, 2 * MB as u64);
    assert!(files[b].have_bytes < 2 * MB as u64, "2 つ目まで落とし切っている");
    let first_completed_at = only(&rows).completed_at;
    assert!(first_completed_at.is_some());

    // 完了のあとで 2 つ目を足すと、続きを落とし始め、もう一度完了する
    engine.set_files(&key, vec![a, b]).await.unwrap();
    let rows = engine.list();
    assert_eq!(only(&rows).state, "downloading");
    assert_eq!(only(&rows).completed_at, None);
    let rows = wait_for(&engine, "2 つとも完了", |r| r[0].state == "completed").await;
    assert_eq!(only(&rows).total_bytes, 4 * MB as u64);
    let folder = engine.output_folder(&key).unwrap();
    for f in ["a.bin", "b.bin"] {
        assert_eq!(
            std::fs::read(folder.join(f)).unwrap(),
            std::fs::read(seed_dir.join("pack").join(f)).unwrap()
        );
    }

    // 削除（ファイルを残す）: 一覧から外れ、ファイルは残る
    engine.remove(&key, true).await.unwrap();
    assert!(engine.list().is_empty());
    assert!(folder.join("a.bin").is_file() && folder.join("b.bin").is_file());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pause_resume_and_pending_error() {
    let tmp = tempfile::tempdir().unwrap();
    let seed_dir = tmp.path().join("seed");
    fill(&seed_dir.join("one.bin"), 4 * MB, 5);
    let (_seeder, torrent, peer) = seed(&seed_dir, "one.bin", Some(2 * MB as u32)).await;

    let dl = tmp.path().join("dl");
    let engine = Engine::new(tmp.path().join("data"), dl.clone(), offline_opts())
        .await
        .unwrap();
    engine.add("one.bin".into(), AddSource::Bytes(torrent), Some(vec![peer]));
    let rows = wait_for(&engine, "落とし始める", |r| {
        r.len() == 1 && r[0].state == "downloading"
    })
    .await;
    let key = only(&rows).key.clone();

    // 途中で止めると「一時停止」。完了日は付かない
    engine.pause(&key).await.unwrap();
    let row = only(&engine.list()).clone();
    assert_eq!(row.state, "paused");
    assert_eq!(row.completed_at, None);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(only(&engine.list()).state, "paused", "止めたのに動いている");

    // 再開すると完了まで進む。ファイルが 1 つの torrent は、保存先にじかに置かれる
    engine.resume(&key).await.unwrap();
    wait_for(&engine, "完了", |r| r[0].state == "completed").await;
    assert_eq!(engine.selected_paths(&key).unwrap(), vec![dl.join("one.bin")]);
    assert_eq!(engine.file_path(&key, 0).unwrap(), dl.join("one.bin"));

    // 壊れた中身を足すと、エラーの行として残り、削除で消せる
    // 画面の command や関連付けからの呼び出しと同じく、ランタイムの外のスレッドから足す
    let from_outside = engine.clone();
    std::thread::spawn(move || {
        from_outside.add_torrent_bytes("broken".into(), b"not a torrent".to_vec())
    })
    .join()
    .expect("ランタイムの外から足せなかった");
    let rows = wait_for(&engine, "エラーの行", |r| r.iter().any(|x| x.state == "error")).await;
    let bad = rows.iter().find(|x| x.state == "error").unwrap();
    assert!(bad.key.starts_with("pending-") && bad.error.is_some());
    engine.remove(&bad.key, false).await.unwrap();
    assert_eq!(engine.list().len(), 1);

    // ファイルが 1 つの torrent を削除しても、保存先のフォルダーは残る
    engine.remove(&key, false).await.unwrap();
    assert!(!dl.join("one.bin").exists());
    assert!(dl.exists());
}
