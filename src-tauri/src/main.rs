// リリースのビルドでは、コンソールの窓を出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod assoc;
mod commands;
mod engine;
mod settings;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use commands::AppState;
use engine::Engine;
use settings::Settings;

fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// 再開用のデータを書き出してから終わる。
fn quit(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        tauri::async_runtime::block_on(state.engine.stop());
    }
    app.exit(0);
}

/// 起動のときの引数（関連付けから渡る magnet のリンクや `.torrent` のパス）を足す。確認なしで、すぐ落とし始める。
fn add_from_args(app: &AppHandle, args: impl IntoIterator<Item = String>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    for arg in args {
        let lower = arg.to_ascii_lowercase();
        let result = if lower.starts_with("magnet:") {
            state.engine.add_url(arg)
        } else if lower.ends_with(".torrent") {
            commands::add_torrent_path(&state.engine, std::path::Path::new(&arg))
        } else {
            continue;
        };
        if let Err(e) = result {
            let _ = app.emit("notice", format!("{e:#}"));
        }
    }
}

/// インストーラーが使う引数。窓を出さずに、関連付けを登録 / 解除して終わる。
fn run_setup_flag(flag: &str) -> Option<i32> {
    #[cfg(windows)]
    {
        let result = match flag {
            "--register" => std::env::current_exe()
                .and_then(|exe| assoc::Assoc::user().register(&exe)),
            "--unregister" => assoc::Assoc::user().unregister(),
            _ => return None,
        };
        assoc::notify_shell();
        Some(if result.is_ok() { 0 } else { 1 })
    }
    #[cfg(not(windows))]
    {
        let _ = flag;
        None
    }
}

fn main() {
    let first_arg = std::env::args().nth(1).unwrap_or_default();
    if let Some(code) = run_setup_flag(&first_arg) {
        std::process::exit(code);
    }
    // `--quit`: 動いているアプリを終わらせる（インストーラーが、上書きの前に使う）。動いていなければ、何もしないで終わる
    let quit_only = first_arg == "--quit";

    tauri::Builder::default()
        // 最初に登録する。すでに動いていたら、引数を動いているほうに渡して、こちらは終わる
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.get(1).is_some_and(|a| a == "--quit") {
                quit(app);
                return;
            }
            add_from_args(app, argv.into_iter().skip(1));
            show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            if quit_only {
                // ここに来るのは、ほかに動いているアプリが無いとき
                std::process::exit(0);
            }
            let data_dir = app.path().app_data_dir()?;
            let default_download_dir = app.path().download_dir()?;
            let settings = Settings::load(&data_dir);
            let active_download_dir = settings
                .download_dir
                .as_ref()
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
                .unwrap_or_else(|| default_download_dir.clone());
            let engine = tauri::async_runtime::block_on(Engine::new(
                data_dir.clone(),
                active_download_dir.clone(),
                Default::default(),
            ))?;
            app.manage(AppState {
                engine,
                data_dir,
                active_download_dir,
                default_download_dir,
                settings: Mutex::new(settings),
            });
            add_from_args(app.handle(), std::env::args().skip(1));

            // トレイ。窓を閉じても、ここに残って落とし続ける。
            let open = MenuItem::with_id(app, "open", "開く", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "終了", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit_item])?;
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().expect("アイコンが無い").clone())
                .tooltip("torrent-client")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main_window(app),
                    "quit" => quit(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // 窓を閉じても終わらせず、隠すだけにする
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_torrents,
            commands::add_magnet,
            commands::add_torrent_file,
            commands::pick_torrent_files,
            commands::pause,
            commands::resume,
            commands::remove,
            commands::get_files,
            commands::set_files,
            commands::open_folder,
            commands::play,
            commands::get_settings,
            commands::set_settings,
            commands::pick_folder,
            commands::pick_exe,
            commands::register_assoc,
            commands::unregister_assoc,
            commands::open_default_apps,
        ])
        .run(tauri::generate_context!())
        .expect("アプリを起動できなかった");
}
