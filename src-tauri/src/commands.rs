//! 画面から呼ぶ command。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::engine::{Engine, FileRow, Row};
use crate::settings::Settings;

pub struct AppState {
    pub engine: Arc<Engine>,
    pub data_dir: PathBuf,
    /// いまのセッションが使っている保存先
    pub active_download_dir: PathBuf,
    /// 設定が空のときの保存先（Windows のユーザーの「ダウンロード」）
    pub default_download_dir: PathBuf,
    pub settings: Mutex<Settings>,
}

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

#[tauri::command]
pub fn list_torrents(state: State<'_, AppState>) -> Vec<Row> {
    state.engine.list()
}

#[tauri::command]
pub fn add_magnet(state: State<'_, AppState>, url: String) -> CmdResult<()> {
    state.engine.add_url(url).map_err(err)
}

/// `.torrent` のファイルを、パスで足す（選ぶボタン、ドラッグ アンド ドロップ、関連付けから）。
#[tauri::command]
pub fn add_torrent_file(state: State<'_, AppState>, path: String) -> CmdResult<()> {
    add_torrent_path(&state.engine, Path::new(&path)).map_err(err)
}

pub fn add_torrent_path(engine: &Arc<Engine>, path: &Path) -> anyhow::Result<()> {
    use anyhow::Context;
    let bytes =
        std::fs::read(path).with_context(|| format!("{} を読めなかった", path.display()))?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "torrent".into());
    engine.add_torrent_bytes(name, bytes);
    Ok(())
}

/// ファイルを選ぶ小窓を出して、選ばれた `.torrent` を足す。足した数を返す。
#[tauri::command]
pub async fn pick_torrent_files(app: AppHandle, state: State<'_, AppState>) -> CmdResult<usize> {
    let picked = app
        .dialog()
        .file()
        .add_filter("torrent", &["torrent"])
        .blocking_pick_files()
        .unwrap_or_default();
    let mut n = 0;
    for f in picked {
        let path = f.into_path().map_err(err)?;
        add_torrent_path(&state.engine, &path).map_err(err)?;
        n += 1;
    }
    Ok(n)
}

#[tauri::command]
pub async fn pause(state: State<'_, AppState>, key: String) -> CmdResult<()> {
    state.engine.pause(&key).await.map_err(err)
}

#[tauri::command]
pub async fn resume(state: State<'_, AppState>, key: String) -> CmdResult<()> {
    state.engine.resume(&key).await.map_err(err)
}

#[tauri::command]
pub async fn remove(state: State<'_, AppState>, key: String, keep_files: bool) -> CmdResult<()> {
    state.engine.remove(&key, keep_files).await.map_err(err)
}

#[tauri::command]
pub fn get_files(state: State<'_, AppState>, key: String) -> CmdResult<Vec<FileRow>> {
    state.engine.files(&key).map_err(err)
}

#[tauri::command]
pub async fn set_files(
    state: State<'_, AppState>,
    key: String,
    indices: Vec<usize>,
) -> CmdResult<()> {
    state.engine.set_files(&key, indices).await.map_err(err)
}

/// 保存先をエクスプローラーで開く。ファイルが 1 つなら、そのファイルを選んだ状態で開く。
#[tauri::command]
pub fn open_folder(state: State<'_, AppState>, key: String) -> CmdResult<()> {
    let paths = state.engine.selected_paths(&key).map_err(err)?;
    let folder = state.engine.output_folder(&key).map_err(err)?;
    match paths.as_slice() {
        [one] if one.exists() => reveal(one),
        _ if folder.is_dir() => open_default(&folder),
        _ => Err("保存先のフォルダーが見つからない".into()),
    }
}

/// `exe` が VLC か（ファイル名が `vlc.exe`。大文字と小文字は区別しない）。
fn is_vlc(exe: &str) -> bool {
    exe.trim()
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("vlc.exe"))
}

/// 再生に使うアプリに、ファイルの前に渡すオプション。
/// VLC で、字幕を出さない設定のときは、字幕のトラックを自動で選ばず、動画の横の字幕のファイルも読まない
/// （VLC のメニューから字幕を選べば、その回は出せる）。ほかのアプリには何も渡さない。
fn player_options(exe: &str, subtitles: bool) -> &'static [&'static str] {
    if is_vlc(exe) && !subtitles {
        &["--sub-language=none", "--no-sub-autodetect-file"]
    } else {
        &[]
    }
}

/// 再生する。`index` があればそのファイル、無ければ、ファイルが 1 つならそれを、複数ならフォルダーごと渡す。
/// 設定のアプリで開けなかったときは、Windows の既定のアプリで開き、その旨を返す。
#[tauri::command]
pub fn play(
    state: State<'_, AppState>,
    key: String,
    index: Option<usize>,
) -> CmdResult<Option<String>> {
    let target = match index {
        Some(i) => state.engine.file_path(&key, i).map_err(err)?,
        None => {
            let paths = state.engine.selected_paths(&key).map_err(err)?;
            match paths.as_slice() {
                [one] => one.clone(),
                _ => state.engine.output_folder(&key).map_err(err)?,
            }
        }
    };
    if !target.exists() {
        return Err("ファイルが見つからない".into());
    }
    let (player, subtitles) = {
        let s = state.settings.lock().unwrap();
        (s.player_exe.clone(), s.player_subtitles)
    };
    if let Some(exe) = player.filter(|p| !p.trim().is_empty()) {
        match Command::new(&exe)
            .args(player_options(&exe, subtitles))
            .arg(&target)
            .spawn()
        {
            Ok(_) => return Ok(None),
            Err(e) => {
                open_default(&target)?;
                return Ok(Some(format!(
                    "再生に使うアプリを起動できなかったので、Windows の既定のアプリで開いた（{e}）"
                )));
            }
        }
    }
    open_default(&target)?;
    Ok(None)
}

/// 画面に返す設定。
#[derive(Serialize)]
pub struct SettingsView {
    /// 設定の値（空なら既定）
    download_dir: String,
    default_download_dir: String,
    /// いま動いているセッションの保存先
    active_download_dir: String,
    player_exe: String,
    player_exe_missing: bool,
    /// VLC で再生するときに、字幕を出さないか
    player_no_subtitles: bool,
    /// 関連付けの状態
    assoc: AssocStatus,
}

/// `magnet:` と `.torrent` の関連付けの状態。
#[derive(Serialize, Default)]
pub struct AssocStatus {
    registered: bool,
    magnet_default: bool,
    torrent_default: bool,
}

#[cfg(windows)]
fn assoc_status() -> AssocStatus {
    let Ok(exe) = std::env::current_exe() else {
        return AssocStatus::default();
    };
    let s = crate::assoc::Assoc::user().status(&exe);
    AssocStatus {
        registered: s.registered,
        magnet_default: s.magnet_default,
        torrent_default: s.torrent_default,
    }
}

#[cfg(not(windows))]
fn assoc_status() -> AssocStatus {
    AssocStatus::default()
}

fn view(state: &AppState) -> SettingsView {
    let s = state.settings.lock().unwrap();
    let player = s.player_exe.clone().unwrap_or_default();
    SettingsView {
        download_dir: s.download_dir.clone().unwrap_or_default(),
        default_download_dir: state.default_download_dir.to_string_lossy().into_owned(),
        active_download_dir: state.active_download_dir.to_string_lossy().into_owned(),
        player_exe_missing: !player.is_empty() && !Path::new(&player).is_file(),
        player_exe: player,
        player_no_subtitles: !s.player_subtitles,
        assoc: assoc_status(),
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> SettingsView {
    view(&state)
}

/// 設定を保存する。空の文字列は「既定に戻す」。保存先は、次に起動したときから使う。
#[tauri::command]
pub fn set_settings(
    state: State<'_, AppState>,
    download_dir: String,
    player_exe: String,
    player_no_subtitles: bool,
) -> CmdResult<SettingsView> {
    let download_dir = download_dir.trim();
    if !download_dir.is_empty() && !Path::new(download_dir).is_dir() {
        return Err("保存先のフォルダーが無い".into());
    }
    let player_exe = player_exe.trim();
    {
        let mut s = state.settings.lock().unwrap();
        s.download_dir = (!download_dir.is_empty()).then(|| download_dir.to_string());
        s.player_exe = (!player_exe.is_empty()).then(|| player_exe.to_string());
        s.player_subtitles = !player_no_subtitles;
        s.save(&state.data_dir).map_err(err)?;
    }
    Ok(view(&state))
}

/// `magnet:` と `.torrent` の関連付けを、いまの exe で `HKCU` に登録する。
#[tauri::command]
pub fn register_assoc(state: State<'_, AppState>) -> CmdResult<SettingsView> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(err)?;
        crate::assoc::Assoc::user().register(&exe).map_err(err)?;
        crate::assoc::notify_shell();
        Ok(view(&state))
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        Err("関連付けは Windows だけ".into())
    }
}

#[tauri::command]
pub fn unregister_assoc(state: State<'_, AppState>) -> CmdResult<SettingsView> {
    #[cfg(windows)]
    {
        crate::assoc::Assoc::user().unregister().map_err(err)?;
        crate::assoc::notify_shell();
        Ok(view(&state))
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        Err("関連付けは Windows だけ".into())
    }
}

/// Windows の「既定のアプリ」の、このアプリのページを開く。
#[tauri::command]
pub fn open_default_apps() -> CmdResult<()> {
    Command::new("explorer.exe")
        .arg("ms-settings:defaultapps?registeredAppUser=torrent-client")
        .spawn()
        .map(|_| ())
        .map_err(err)
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> CmdResult<Option<String>> {
    match app.dialog().file().blocking_pick_folder() {
        Some(f) => Ok(Some(
            f.into_path().map_err(err)?.to_string_lossy().into_owned(),
        )),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn pick_exe(app: AppHandle) -> CmdResult<Option<String>> {
    match app
        .dialog()
        .file()
        .add_filter("アプリ", &["exe"])
        .blocking_pick_file()
    {
        Some(f) => Ok(Some(
            f.into_path().map_err(err)?.to_string_lossy().into_owned(),
        )),
        None => Ok(None),
    }
}

/// Windows の既定のアプリで開く（フォルダーならエクスプローラー）。
fn open_default(path: &Path) -> CmdResult<()> {
    #[cfg(windows)]
    let r = Command::new("explorer.exe").arg(path).spawn();
    #[cfg(not(windows))]
    let r = Command::new("xdg-open").arg(path).spawn();
    r.map(|_| ()).map_err(err)
}

/// エクスプローラーで、そのファイルを選んだ状態で開く。
fn reveal(path: &Path) -> CmdResult<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // explorer は `/select,"パス"` の形しか受けないので、引用のしかたを自分で決める
        Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(err)
    }
    #[cfg(not(windows))]
    {
        open_default(path.parent().unwrap_or(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_SUBTITLES: &[&str] = &["--sub-language=none", "--no-sub-autodetect-file"];

    #[test]
    fn vlc_gets_no_subtitle_options_by_default() {
        for exe in [
            r"C:\Program Files\VideoLAN\VLC\vlc.exe",
            r"C:\Program Files\VideoLAN\VLC\VLC.EXE",
            "C:/Program Files/VideoLAN/VLC/vlc.exe",
            "vlc.exe",
            r"  C:\apps\vlc.exe ",
        ] {
            assert_eq!(player_options(exe, false), NO_SUBTITLES, "{exe}");
        }
    }

    #[test]
    fn nothing_is_added_when_subtitles_are_on_or_the_app_is_not_vlc() {
        assert!(player_options(r"C:\Program Files\VideoLAN\VLC\vlc.exe", true).is_empty());
        for exe in [
            r"C:\apps\mpv.exe",
            r"C:\apps\vlc.exe\other.exe",
            r"C:\apps\notvlc.exe",
            r"C:\apps\vlc",
            "",
        ] {
            assert!(player_options(exe, false).is_empty(), "{exe}");
        }
    }
}
