// リリースのビルドでは、コンソールの窓を出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod engine;
mod settings;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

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

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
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
        ])
        .run(tauri::generate_context!())
        .expect("アプリを起動できなかった");
}
