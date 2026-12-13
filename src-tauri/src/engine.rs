//! librqbit の Session を包む。Tauri には依存しない（試験を Linux でそのまま動かすため）。
//!
//! 一覧は「落として、まだ削除していないもの」の台帳。完了したらアップロードを止め（一時停止）、
//! 項目は残す。消えるのは、利用者が削除したときだけ。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, bail};
use librqbit::api::TorrentIdOrHash;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, Magnet, Session,
    SessionOptions, SessionPersistenceConfig, TorrentStatsState,
};
use serde::{Deserialize, Serialize};

type Handle = Arc<ManagedTorrent>;

/// 一覧の 1 行。
#[derive(Serialize, Clone, Debug)]
pub struct Row {
    /// info hash（16 進 40 文字）。情報の取得中は `pending-N`。
    pub key: String,
    pub name: String,
    /// resolving / checking / downloading / paused / completed / missing / error
    pub state: &'static str,
    /// 選んだファイルの合計
    pub total_bytes: u64,
    pub progress_bytes: u64,
    pub down_bps: u64,
    pub up_bps: u64,
    pub eta_secs: Option<u64>,
    /// 完了した時刻（UNIX 秒）
    pub completed_at: Option<u64>,
    pub error: Option<String>,
    pub file_count: usize,
}

/// torrent の中のファイル 1 つ。
#[derive(Serialize, Clone, Debug)]
pub struct FileRow {
    pub index: usize,
    pub path: String,
    pub size: u64,
    pub selected: bool,
    pub have_bytes: u64,
}

/// librqbit が持たない情報。データのフォルダーの `meta.json` に置く。
#[derive(Serialize, Deserialize, Default)]
struct Meta {
    /// info hash → 完了した時刻（UNIX 秒）
    completed: HashMap<String, u64>,
}

struct Pending {
    key: String,
    name: String,
    error: Option<String>,
    abort: Option<tokio::task::AbortHandle>,
}

pub struct Engine {
    session: Arc<Session>,
    /// タスクを起動する先。command やトレイ、関連付けからの呼び出しは、ランタイムの外のスレッドから来る
    rt: tokio::runtime::Handle,
    meta_path: PathBuf,
    meta: Mutex<Meta>,
    pending: Mutex<Vec<Pending>>,
    next_pending: AtomicU64,
    /// 完了したのに、ファイルが見つからないもの
    missing: Mutex<HashSet<String>>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn parse_key(key: &str) -> anyhow::Result<TorrentIdOrHash> {
    if key.len() != 40 {
        bail!("この項目は、まだ情報の取得中");
    }
    TorrentIdOrHash::parse(key)
}

impl Engine {
    /// `data_dir`: 再開用のデータと `meta.json` を置く。`download_dir`: 保存先。
    pub async fn new(
        data_dir: PathBuf,
        download_dir: PathBuf,
        mut opts: SessionOptions,
    ) -> anyhow::Result<Arc<Self>> {
        std::fs::create_dir_all(&data_dir).context("データのフォルダーを作れなかった")?;
        opts.fastresume = true;
        opts.persistence = Some(SessionPersistenceConfig::Json {
            folder: Some(data_dir.join("session")),
        });
        let session = Session::new_with_opts(download_dir, opts)
            .await
            .context("エンジンを起動できなかった")?;
        let meta_path = data_dir.join("meta.json");
        let meta = std::fs::read(&meta_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let engine = Arc::new(Self {
            session,
            rt: tokio::runtime::Handle::current(),
            meta_path,
            meta: Mutex::new(meta),
            pending: Mutex::new(Vec::new()),
            next_pending: AtomicU64::new(1),
            missing: Mutex::new(HashSet::new()),
        });
        let weak = Arc::downgrade(&engine);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                match weak.upgrade() {
                    Some(e) => e.tick().await,
                    None => break,
                }
            }
        });
        Ok(engine)
    }

    fn handles(&self) -> Vec<Handle> {
        self.session
            .with_torrents(|it| it.map(|(_, h)| h.clone()).collect())
    }

    fn handle(&self, key: &str) -> anyhow::Result<Handle> {
        self.session
            .get(parse_key(key)?)
            .context("この項目は、もう一覧に無い")
    }

    fn save_meta(&self, meta: &Meta) {
        if let Ok(b) = serde_json::to_vec_pretty(meta) {
            let tmp = self.meta_path.with_extension("json.tmp");
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(&tmp, &self.meta_path);
            }
        }
    }

    /// 1 秒ごとに呼ぶ。完了したものを止め、完了日を記録し、ファイルがあるかを見る。
    pub async fn tick(&self) {
        let mut missing = HashSet::new();
        for h in self.handles() {
            let stats = h.stats();
            if !stats.finished {
                continue;
            }
            let key = h.info_hash().as_string();
            if matches!(stats.state, TorrentStatsState::Live) {
                // 完了したら、アップロードを止める。項目は残す。
                let _ = self.session.pause(&h).await;
            }
            {
                let mut meta = self.meta.lock().unwrap();
                if !meta.completed.contains_key(&key) {
                    meta.completed.insert(key.clone(), now_secs());
                    self.save_meta(&meta);
                }
            }
            if !selected_files_exist(&h) {
                missing.insert(key);
            }
        }
        *self.missing.lock().unwrap() = missing;
    }

    pub fn list(&self) -> Vec<Row> {
        let meta = self.meta.lock().unwrap();
        let missing = self.missing.lock().unwrap();
        let mut rows: Vec<Row> = self
            .handles()
            .iter()
            .map(|h| {
                let key = h.info_hash().as_string();
                let stats = h.stats();
                let state = match stats.state {
                    TorrentStatsState::Error => "error",
                    // 確認の途中で一時停止したものは、確認が止まっている。「再開」で続きから確認する
                    TorrentStatsState::Initializing { paused: true } => "paused",
                    TorrentStatsState::Initializing { .. } => "checking",
                    _ if stats.finished && missing.contains(&key) => "missing",
                    _ if stats.finished => "completed",
                    TorrentStatsState::Live => "downloading",
                    TorrentStatsState::Paused => "paused",
                };
                let live = stats.live.as_ref().filter(|_| !stats.finished);
                Row {
                    name: h.name().unwrap_or_else(|| key.clone()),
                    state,
                    total_bytes: stats.total_bytes,
                    progress_bytes: stats.progress_bytes,
                    down_bps: live.map(|l| l.download_speed.as_bytes()).unwrap_or(0),
                    up_bps: live.map(|l| l.upload_speed.as_bytes()).unwrap_or(0),
                    eta_secs: live.and_then(|l| eta_secs(l)),
                    completed_at: meta.completed.get(&key).copied().filter(|_| stats.finished),
                    error: stats.error,
                    file_count: h.with_metadata(|m| m.file_infos.len()).unwrap_or(0),
                    key,
                }
            })
            .collect();
        // 途中のものを上に、完了したものは新しい順に
        rows.sort_by(|a, b| match (a.completed_at, b.completed_at) {
            (None, None) => a.name.cmp(&b.name),
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => y.cmp(&x).then_with(|| a.name.cmp(&b.name)),
        });
        let pending = self.pending.lock().unwrap();
        let mut out: Vec<Row> = pending
            .iter()
            .map(|p| Row {
                key: p.key.clone(),
                name: p.name.clone(),
                state: if p.error.is_some() { "error" } else { "resolving" },
                total_bytes: 0,
                progress_bytes: 0,
                down_bps: 0,
                up_bps: 0,
                eta_secs: None,
                completed_at: None,
                error: p.error.clone(),
                file_count: 0,
            })
            .collect();
        out.append(&mut rows);
        out
    }

    /// magnet のリンクか、http(s) の `.torrent` の URL を足す。すぐ戻り、情報の取得は裏で進む。
    pub fn add_url(self: &Arc<Self>, url: String) -> anyhow::Result<()> {
        let url = url.trim().to_string();
        if url.is_empty() {
            bail!("リンクが空");
        }
        let name = Magnet::parse(&url)
            .ok()
            .and_then(|m| m.name)
            .unwrap_or_else(|| "情報の取得中…".to_string());
        self.add(name, AddSource::Url(url), None);
        Ok(())
    }

    /// `.torrent` のファイルの中身を足す。
    pub fn add_torrent_bytes(self: &Arc<Self>, name: String, bytes: Vec<u8>) {
        self.add(name, AddSource::Bytes(bytes), None);
    }

    /// `initial_peers` は試験用（最初につなぐ相手を決める）。
    fn add(
        self: &Arc<Self>,
        name: String,
        source: AddSource,
        initial_peers: Option<Vec<std::net::SocketAddr>>,
    ) {
        let key = format!("pending-{}", self.next_pending.fetch_add(1, Ordering::Relaxed));
        let this = self.clone();
        let task_key = key.clone();
        // タスクが先に終わっても取りこぼさないよう、ロックを持ったまま起動して登録する
        let mut pending = self.pending.lock().unwrap();
        let task = self.rt.spawn(async move {
            let add = match source {
                AddSource::Url(u) => AddTorrent::from_url(u),
                AddSource::Bytes(b) => AddTorrent::from_bytes(b),
            };
            let opts = AddTorrentOptions {
                // 途中まで落としたファイルの続きから再開できるようにする
                overwrite: true,
                initial_peers,
                ..Default::default()
            };
            let result = this.session.add_torrent(add, Some(opts)).await;
            let mut pending = this.pending.lock().unwrap();
            match result {
                Ok(AddTorrentResponse::Added(..)) | Ok(AddTorrentResponse::AlreadyManaged(..)) => {
                    pending.retain(|p| p.key != task_key);
                }
                Ok(AddTorrentResponse::ListOnly(_)) => {
                    pending.retain(|p| p.key != task_key);
                }
                Err(e) => {
                    if let Some(p) = pending.iter_mut().find(|p| p.key == task_key) {
                        p.error = Some(format!("{e:#}"));
                        p.abort = None;
                    }
                }
            }
        });
        pending.push(Pending {
            key,
            name,
            error: None,
            abort: Some(task.abort_handle()),
        });
    }

    pub async fn pause(&self, key: &str) -> anyhow::Result<()> {
        let h = self.handle(key)?;
        self.session.pause(&h).await
    }

    pub async fn resume(&self, key: &str) -> anyhow::Result<()> {
        let h = self.handle(key)?;
        self.session.unpause(&h).await
    }

    /// 一覧から外す。`keep_files` が false なら、落としたファイルも消す。
    pub async fn remove(&self, key: &str, keep_files: bool) -> anyhow::Result<()> {
        if key.starts_with("pending-") {
            let mut pending = self.pending.lock().unwrap();
            if let Some(p) = pending.iter().find(|p| p.key == key)
                && let Some(a) = &p.abort
            {
                a.abort();
            }
            pending.retain(|p| p.key != key);
            return Ok(());
        }
        let id = parse_key(key)?;
        self.session.delete(id, !keep_files).await?;
        let mut meta = self.meta.lock().unwrap();
        if meta.completed.remove(key).is_some() {
            self.save_meta(&meta);
        }
        self.missing.lock().unwrap().remove(key);
        Ok(())
    }

    pub fn files(&self, key: &str) -> anyhow::Result<Vec<FileRow>> {
        let h = self.handle(key)?;
        let selected: Option<HashSet<usize>> = h.only_files().map(|v| v.into_iter().collect());
        let have = h.stats().file_progress;
        h.with_metadata(|m| {
            m.file_infos
                .iter()
                .enumerate()
                .filter(|(_, f)| !f.attrs.padding)
                .map(|(i, f)| FileRow {
                    index: i,
                    path: f.relative_filename.to_string_lossy().replace('\\', "/"),
                    size: f.len,
                    selected: selected.as_ref().is_none_or(|s| s.contains(&i)),
                    have_bytes: have.get(i).copied().unwrap_or(0),
                })
                .collect()
        })
    }

    /// 落とすファイルを選び直す。完了していたものに足したら、続きを落とし始める。
    pub async fn set_files(&self, key: &str, indices: Vec<usize>) -> anyhow::Result<()> {
        if indices.is_empty() {
            bail!("ファイルを 1 つは選ぶ");
        }
        let h = self.handle(key)?;
        let set: HashSet<usize> = indices.into_iter().collect();
        self.session.update_only_files(&h, &set).await?;
        let stats = h.stats();
        if !stats.finished {
            let was_completed = {
                let mut meta = self.meta.lock().unwrap();
                let was = meta.completed.remove(key).is_some();
                if was {
                    self.save_meta(&meta);
                }
                was
            };
            // 完了で止めていたものだけ動かす。利用者が途中で止めたものは、止めたままにする。
            if was_completed && matches!(stats.state, TorrentStatsState::Paused) {
                self.session.unpause(&h).await?;
            }
        }
        Ok(())
    }

    /// この torrent のファイルが置かれているフォルダー。
    pub fn output_folder(&self, key: &str) -> anyhow::Result<PathBuf> {
        Ok(self.handle(key)?.output_folder().to_path_buf())
    }

    /// 選んであるファイルの、ディスクの上のパス（torrent の中の順）。
    pub fn selected_paths(&self, key: &str) -> anyhow::Result<Vec<PathBuf>> {
        let h = self.handle(key)?;
        let folder = h.output_folder().to_path_buf();
        Ok(self
            .files(key)?
            .into_iter()
            .filter(|f| f.selected)
            .map(|f| folder.join(f.path))
            .collect())
    }

    /// ファイル 1 つの、ディスクの上のパス。
    pub fn file_path(&self, key: &str, index: usize) -> anyhow::Result<PathBuf> {
        let h = self.handle(key)?;
        let rel = h
            .with_metadata(|m| m.file_infos.get(index).map(|f| f.relative_filename.clone()))?
            .context("そのファイルは無い")?;
        Ok(h.output_folder().join(rel))
    }

    /// 終了のとき。再開用のデータを書き出して止める。
    pub async fn stop(&self) {
        self.session.stop().await;
    }
}

enum AddSource {
    Url(String),
    Bytes(Vec<u8>),
}

fn eta_secs(live: &librqbit::api::LiveStats) -> Option<u64> {
    // 残り時間の型は中の Duration を見せないので、JSON にして取り出す
    let v = serde_json::to_value(live.time_remaining.as_ref()?).ok()?;
    v.get("duration")?.get("secs")?.as_u64()
}

fn selected_files_exist(h: &Handle) -> bool {
    let selected: Option<HashSet<usize>> = h.only_files().map(|v| v.into_iter().collect());
    let folder: &Path = h.output_folder();
    h.with_metadata(|m| {
        m.file_infos
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                !f.attrs.padding && f.len > 0 && selected.as_ref().is_none_or(|s| s.contains(i))
            })
            .all(|(_, f)| folder.join(&f.relative_filename).is_file())
    })
    .unwrap_or(true)
}

#[cfg(test)]
mod tests;
