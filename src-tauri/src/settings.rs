//! 設定。データのフォルダーの `settings.json` に置く（PC ごとの値なので、リポジトリには入れない）。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Settings {
    /// 保存先。None なら Windows のユーザーの「ダウンロード」。
    #[serde(default)]
    pub download_dir: Option<String>,
    /// 再生に使うアプリの exe。None なら Windows の既定のアプリ。
    #[serde(default)]
    pub player_exe: Option<String>,
    /// 初回の、再生に使うアプリの自動検出を済ませたか。
    #[serde(default)]
    pub player_detected: bool,
    /// VLC で再生するときに、字幕を出すか。既定（項目が無いときも）は、出さない。
    #[serde(default)]
    pub player_subtitles: bool,
}

impl Settings {
    fn path(data_dir: &Path) -> PathBuf {
        data_dir.join("settings.json")
    }

    /// 読む。初めてのときは、VLC を探して入れる。
    pub fn load(data_dir: &Path) -> Self {
        let mut s: Settings = std::fs::read(Self::path(data_dir))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !s.player_detected {
            s.player_detected = true;
            if s.player_exe.is_none() {
                s.player_exe = detect_vlc();
            }
            let _ = s.save(data_dir);
        }
        s
    }

    pub fn save(&self, data_dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(data_dir)?;
        let path = Self::path(data_dir);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }
}

/// VLC の exe を、レジストリの `App Paths\vlc.exe` から探す。
#[cfg(windows)]
pub fn detect_vlc() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    };
    const KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\vlc.exe";
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let found = RegKey::predef(root)
                .open_subkey_with_flags(KEY, KEY_READ | view)
                .and_then(|k| k.get_value::<String, _>(""));
            if let Ok(p) = found
                && Path::new(&p).is_file()
            {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(not(windows))]
pub fn detect_vlc() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_load_marks_detection_done_and_roundtrips() {
        let tmp = tempfile::tempdir().unwrap();
        let s = Settings::load(tmp.path());
        assert!(s.player_detected);
        assert_eq!(s.download_dir, None);

        let mut s2 = s.clone();
        s2.download_dir = Some("/somewhere".into());
        s2.player_exe = None;
        s2.save(tmp.path()).unwrap();
        let s3 = Settings::load(tmp.path());
        assert_eq!(s3.download_dir.as_deref(), Some("/somewhere"));
        // 利用者が空にしたあとは、もう自動では入れ直さない
        assert_eq!(s3.player_exe, None);
    }

    #[test]
    fn subtitles_are_off_unless_saved_on() {
        let tmp = tempfile::tempdir().unwrap();
        // 項目が無い、前の版の settings.json
        std::fs::write(
            tmp.path().join("settings.json"),
            br#"{"download_dir":null,"player_exe":null,"player_detected":true}"#,
        )
        .unwrap();
        let mut s = Settings::load(tmp.path());
        assert!(!s.player_subtitles);

        s.player_subtitles = true;
        s.save(tmp.path()).unwrap();
        assert!(Settings::load(tmp.path()).player_subtitles);
    }
}
