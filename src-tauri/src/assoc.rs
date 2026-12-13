//! `magnet:` と `.torrent` の関連付けを、`HKCU` に登録する / 解除する。
//!
//! 管理者の権限は要らない。書くのは次の場所だけ（どれも `HKCU` の下）。
//!
//! - `Software\Classes\torrent-client.torrent`、`Software\Classes\torrent-client.magnet`: このアプリの ProgID
//! - `Software\Classes\.torrent`: `OpenWithProgids` に足す。既定の値が空なら、このアプリにする
//! - `Software\Classes\magnet`: キーが無いときだけ作る（ほかのアプリが作ったものは変えない）
//! - `Software\torrent-client\Capabilities` と `Software\RegisteredApplications`: Windows の「既定のアプリ」に出すため
//!
//! Windows が利用者の選択（`UserChoice`）を持っているときは、そちらが勝つ。アプリからは変えられないので、
//! そのときは Windows の「既定のアプリ」で選んでもらう。

use std::io;
use std::path::Path;

use serde::Serialize;
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const APP: &str = "torrent-client";
const PROGID_TORRENT: &str = "torrent-client.torrent";
const PROGID_MAGNET: &str = "torrent-client.magnet";
/// `Software\Classes\magnet` を、このアプリが作ったことの印
const MARKER: &str = "RegisteredBy";

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Status {
    /// このアプリの ProgID が、いまの exe を指している
    pub registered: bool,
    /// `magnet:` を開くと、このアプリが動く
    pub magnet_default: bool,
    /// `.torrent` を開くと、このアプリが動く
    pub torrent_default: bool,
}

/// `HKCU` の下の場所。試験では、`prefix` で別の場所に向ける。
pub struct Assoc {
    prefix: String,
}

impl Assoc {
    pub fn user() -> Self {
        Assoc {
            prefix: String::new(),
        }
    }

    fn path(&self, sub: &str) -> String {
        format!("{}{}", self.prefix, sub)
    }

    fn hkcu() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }

    fn open(&self, sub: &str) -> Option<RegKey> {
        Self::hkcu().open_subkey(self.path(sub)).ok()
    }

    fn create(&self, sub: &str) -> io::Result<RegKey> {
        Ok(Self::hkcu().create_subkey(self.path(sub))?.0)
    }

    fn read(&self, sub: &str, name: &str) -> Option<String> {
        self.open(sub)?.get_value::<String, _>(name).ok()
    }

    fn delete_tree(&self, sub: &str) -> io::Result<()> {
        match Self::hkcu().delete_subkey_all(self.path(sub)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// 値もサブキーも無いキーなら消す。
    fn delete_if_empty(&self, sub: &str) {
        if let Some(k) = self.open(sub)
            && k.enum_keys().next().is_none()
            && k.enum_values().next().is_none()
        {
            let _ = Self::hkcu().delete_subkey(self.path(sub));
        }
    }

    pub fn register(&self, exe: &Path) -> io::Result<()> {
        let command = command_for(exe);
        let icon = format!("\"{}\",0", exe.display());

        for (progid, label) in [
            (PROGID_TORRENT, "Torrent ファイル"),
            (PROGID_MAGNET, "URL:Magnet URI"),
        ] {
            let base = format!(r"Software\Classes\{progid}");
            let k = self.create(&base)?;
            k.set_value("", &label)?;
            if progid == PROGID_MAGNET {
                k.set_value("URL Protocol", &"")?;
            }
            self.create(&format!(r"{base}\DefaultIcon"))?
                .set_value("", &icon)?;
            self.create(&format!(r"{base}\shell\open\command"))?
                .set_value("", &command)?;
        }

        // .torrent
        self.create(r"Software\Classes\.torrent\OpenWithProgids")?
            .set_value(PROGID_TORRENT, &"")?;
        let ext = self.create(r"Software\Classes\.torrent")?;
        let current = ext.get_value::<String, _>("").unwrap_or_default();
        if current.is_empty() || current == PROGID_TORRENT {
            ext.set_value("", &PROGID_TORRENT)?;
        }

        // magnet: ほかのアプリが HKCU に作ったキーは変えない
        let ours = match self.open(r"Software\Classes\magnet") {
            None => true,
            Some(k) => k.get_value::<String, _>(MARKER).is_ok_and(|v| v == APP),
        };
        if ours {
            let k = self.create(r"Software\Classes\magnet")?;
            k.set_value("", &"URL:Magnet URI")?;
            k.set_value("URL Protocol", &"")?;
            k.set_value(MARKER, &APP)?;
            self.create(r"Software\Classes\magnet\shell\open\command")?
                .set_value("", &command)?;
        }

        // Windows の「既定のアプリ」に出す
        let cap = self.create(r"Software\torrent-client\Capabilities")?;
        cap.set_value("ApplicationName", &APP)?;
        cap.set_value(
            "ApplicationDescription",
            &"BitTorrent のダウンロード アプリ",
        )?;
        self.create(r"Software\torrent-client\Capabilities\FileAssociations")?
            .set_value(".torrent", &PROGID_TORRENT)?;
        self.create(r"Software\torrent-client\Capabilities\URLAssociations")?
            .set_value("magnet", &PROGID_MAGNET)?;
        self.create(r"Software\RegisteredApplications")?
            .set_value(APP, &r"Software\torrent-client\Capabilities")?;
        Ok(())
    }

    pub fn unregister(&self) -> io::Result<()> {
        self.delete_tree(&format!(r"Software\Classes\{PROGID_TORRENT}"))?;
        self.delete_tree(&format!(r"Software\Classes\{PROGID_MAGNET}"))?;

        if let Ok((k, _)) =
            Self::hkcu().create_subkey(self.path(r"Software\Classes\.torrent\OpenWithProgids"))
        {
            let _ = k.delete_value(PROGID_TORRENT);
        }
        self.delete_if_empty(r"Software\Classes\.torrent\OpenWithProgids");
        if self.read(r"Software\Classes\.torrent", "").as_deref() == Some(PROGID_TORRENT)
            && let Ok(k) = self.create(r"Software\Classes\.torrent")
        {
            let _ = k.delete_value("");
        }
        self.delete_if_empty(r"Software\Classes\.torrent");

        if self.read(r"Software\Classes\magnet", MARKER).as_deref() == Some(APP) {
            self.delete_tree(r"Software\Classes\magnet")?;
        }

        self.delete_tree(r"Software\torrent-client")?;
        if let Ok(k) = self.create(r"Software\RegisteredApplications") {
            let _ = k.delete_value(APP);
        }
        Ok(())
    }

    pub fn status(&self, exe: &Path) -> Status {
        let command = command_for(exe);
        let progid_ok = |progid: &str| {
            self.read(&format!(r"Software\Classes\{progid}\shell\open\command"), "")
                .is_some_and(|c| c.eq_ignore_ascii_case(&command))
        };
        let registered = progid_ok(PROGID_TORRENT) && progid_ok(PROGID_MAGNET);

        // 利用者の選択（UserChoice）があれば、そちらが勝つ
        let magnet_default = registered
            && match self.read(
                r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\magnet\UserChoice",
                "ProgId",
            ) {
                Some(p) => p == PROGID_MAGNET,
                None => self
                    .read(r"Software\Classes\magnet\shell\open\command", "")
                    .is_some_and(|c| c.eq_ignore_ascii_case(&command)),
            };
        let torrent_default = registered
            && match self.read(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.torrent\UserChoice",
                "ProgId",
            ) {
                Some(p) => p == PROGID_TORRENT,
                None => self.read(r"Software\Classes\.torrent", "").as_deref()
                    == Some(PROGID_TORRENT),
            };
        Status {
            registered,
            magnet_default,
            torrent_default,
        }
    }
}

fn command_for(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

/// 関連付けが変わったことを、エクスプローラーに知らせる。
pub fn notify_shell() {
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as _,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 試験用の場所（`HKCU\Software\torrent-client-test-<pid>`）。終わったら消す。
    struct Scratch(Assoc, String);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let root = format!(r"Software\torrent-client-test-{}-{tag}", std::process::id());
            let _ = Assoc::hkcu().delete_subkey_all(&root);
            Scratch(
                Assoc {
                    prefix: format!(r"{root}\"),
                },
                root,
            )
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = Assoc::hkcu().delete_subkey_all(&self.1);
        }
    }

    #[test]
    fn register_then_unregister_leaves_nothing() {
        let s = Scratch::new("clean");
        let a = &s.0;
        let exe = Path::new(r"C:\somewhere\torrent-client.exe");
        assert_eq!(a.status(exe), Status::default());

        a.register(exe).unwrap();
        assert_eq!(
            a.status(exe),
            Status {
                registered: true,
                magnet_default: true,
                torrent_default: true
            }
        );
        assert_eq!(
            a.read(r"Software\Classes\magnet\shell\open\command", "")
                .unwrap(),
            r#""C:\somewhere\torrent-client.exe" "%1""#
        );
        // exe を別の場所に動かしたら、登録されていない扱い
        assert!(
            !a.status(Path::new(r"C:\other\torrent-client.exe"))
                .registered
        );
        // 2 回登録しても同じ
        a.register(exe).unwrap();

        a.unregister().unwrap();
        assert_eq!(a.status(exe), Status::default());
        let classes = a.open(r"Software\Classes").unwrap();
        assert_eq!(classes.enum_keys().count(), 0, "Classes に何か残った");
        assert!(a.open(r"Software\torrent-client").is_none());
        assert_eq!(
            a.open(r"Software\RegisteredApplications")
                .unwrap()
                .enum_values()
                .count(),
            0
        );
    }

    #[test]
    fn other_apps_keys_are_left_alone() {
        let s = Scratch::new("other");
        let a = &s.0;
        let exe = Path::new(r"C:\somewhere\torrent-client.exe");
        // ほかのアプリが、HKCU に magnet と .torrent を登録している
        a.create(r"Software\Classes\magnet\shell\open\command")
            .unwrap()
            .set_value("", &r#""C:\other\other.exe" "%1""#)
            .unwrap();
        a.create(r"Software\Classes\.torrent")
            .unwrap()
            .set_value("", &"other.torrent")
            .unwrap();
        // 利用者が、Windows の設定で magnet をこのアプリにしている
        a.create(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\magnet\UserChoice")
            .unwrap()
            .set_value("ProgId", &PROGID_MAGNET)
            .unwrap();

        a.register(exe).unwrap();
        assert_eq!(
            a.status(exe),
            Status {
                registered: true,
                magnet_default: true, // UserChoice が勝つ
                torrent_default: false
            }
        );

        a.unregister().unwrap();
        assert_eq!(
            a.read(r"Software\Classes\magnet\shell\open\command", "")
                .unwrap(),
            r#""C:\other\other.exe" "%1""#
        );
        assert_eq!(
            a.read(r"Software\Classes\.torrent", "").unwrap(),
            "other.torrent"
        );
    }
}
