use super::{Installer, Result};
use std::{fs::File, path::PathBuf};

const OPEN: &str = "无法打开安装包，请前往 GitHub 下载";
pub struct Verified {
    path: PathBuf,
    _file: File,
}

impl Installer {
    /// Recheck even a previously verified download. Hold the file through launch.
    pub fn prepare(&self) -> Result<Verified> {
        let file = self.package.verify_file(&self.path)?;
        let path = self.path.clone();
        // Give the OS the same Internet-origin information as a browser download.
        #[cfg(windows)]
        {
            let mut zone = path.as_os_str().to_owned();
            zone.push(":Zone.Identifier");
            std::fs::write(
                zone,
                format!(
                    "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={}\r\n",
                    self.package.url
                ),
            )
            .map_err(|_| OPEN)?;
        }
        #[cfg(target_os = "macos")]
        {
            let quarantine = format!(
                "0081;{:x};LightDict;{}",
                chrono::Utc::now().timestamp(),
                uuid::Uuid::new_v4()
            );
            if !std::process::Command::new("/usr/bin/xattr")
                .args(["-w", "com.apple.quarantine", &quarantine])
                .arg(&path)
                .status()
                .is_ok_and(|s| s.success())
            {
                return Err(OPEN);
            }
        }
        Ok(Verified { path, _file: file })
    }
}

impl Verified {
    // A visible, user-confirmed installation. Never request elevation or silent flags.
    #[cfg(windows)]
    pub fn open(self) -> Result<()> {
        use std::{
            os::windows::ffi::OsStrExt,
            ptr::{null, null_mut},
        };
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let path: Vec<_> = self.path.as_os_str().encode_wide().chain([0]).collect();
        // The path is a locally constructed, NUL-terminated absolute filename.
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                null(),
                path.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            Err(OPEN)
        } else {
            Ok(())
        }
    }
    #[cfg(target_os = "macos")]
    pub fn open(self) -> Result<()> {
        if std::process::Command::new("/usr/bin/open")
            .arg(self.path)
            .status()
            .is_ok_and(|s| s.success())
        {
            Ok(())
        } else {
            Err(OPEN)
        }
    }
}
