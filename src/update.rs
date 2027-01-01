//! Check the public LightDict release feed, without access to translation credentials.
//! A check only reads metadata. Download and launching the installer are separate actions.
use crate::{Result, catalog};
use reqwest::{Client, redirect::Policy};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES: &str = "https://github.com/yankoqiu/light-dict/releases/latest";
const API: &str = "https://api.github.com/repos/yankoqiu/light-dict/releases/latest";
const MAX_METADATA: usize = 1024 * 1024;
const MAX_INSTALLER: u64 = 256 * 1024 * 1024;
const UNAVAILABLE: &str = "无法连接 GitHub，请检查网络或稍后重试";
const INVALID: &str = "无法识别正式版本信息，请前往 GitHub 查看";
const DOWNLOAD: &str = "安装包下载失败，请重试或前往 GitHub 下载";
const DISK: &str = "无法保存更新，请检查磁盘空间和目录权限";
const MISMATCH: &str = "安装包大小或 SHA-256 校验不符，已停止更新";
pub const CANCELLED: &str = "已取消下载";
const AGENT: &str = concat!("LightDict/", env!("CARGO_PKG_VERSION"));

#[derive(Deserialize)]
struct Metadata {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
    state: String,
}

#[derive(Clone, Debug)]
pub struct Release {
    version: Version,
    package: Option<Package>,
}

#[derive(Clone, Debug)]
struct Package {
    cache_name: String,
    url: String,
    bytes: u64,
    sha256: String,
}

fn platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("windows-x64-setup.exe"),
        ("macos", "aarch64") => Some("macos-arm64.dmg"),
        _ => None,
    }
}

fn parse(bytes: &[u8], current: &str, target: Option<&str>) -> Result<Option<Release>> {
    let info: Metadata = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let version =
        Version::parse(info.tag_name.strip_prefix('v').ok_or(INVALID)?).map_err(|_| INVALID)?;
    if info.draft || info.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
        return Err(INVALID);
    }
    if version <= Version::parse(current).map_err(|_| INVALID)? {
        return Ok(None);
    }
    // Build both paths ourselves. Neither a remote filename nor a URL is used verbatim.
    let package = target.and_then(|target| {
        let filename = format!("LightDict-{version}-{target}");
        let url = format!(
            "https://github.com/yankoqiu/light-dict/releases/download/v{version}/{filename}"
        );
        let mut matches = info.assets.iter().filter(|a| a.name == filename);
        let asset = matches.next()?;
        let hash = asset.digest.as_ref()?.strip_prefix("sha256:")?;
        if matches.next().is_some()
            || asset.state != "uploaded"
            || asset.browser_download_url != url
            || !(1..=MAX_INSTALLER).contains(&asset.size)
            || hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        Some(Package {
            // Keep only one complete installer per platform, even across upgrades.
            cache_name: format!("LightDict-{target}"),
            url,
            bytes: asset.size,
            sha256: hash.into(),
        })
    });
    Ok(Some(Release { version, package }))
}

pub async fn check() -> Result<Option<Release>> {
    check_from(CURRENT).await
}

async fn check_from(current: &str) -> Result<Option<Release>> {
    let mut response = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(15))
        .user_agent(AGENT)
        .build()
        .map_err(|_| UNAVAILABLE)?
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| UNAVAILABLE)?;
    match response.status().as_u16() {
        200 => (),
        403 | 429 => return Err("GitHub 暂时限制了请求，请稍后再试"),
        404 => return Err("暂时没有可用的公开版本"),
        _ => return Err(UNAVAILABLE),
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| UNAVAILABLE)? {
        if body.len() + chunk.len() > MAX_METADATA {
            return Err(INVALID);
        }
        body.extend_from_slice(&chunk);
    }
    parse(&body, current, platform())
}

#[derive(Default)]
pub struct Progress {
    received: AtomicU64,
    cancelled: AtomicBool,
}
impl Progress {
    pub fn received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

impl Release {
    pub fn version(&self) -> &Version {
        &self.version
    }
    pub fn page(&self) -> String {
        format!(
            "https://github.com/yankoqiu/light-dict/releases/tag/v{}",
            self.version
        )
    }
    pub fn bytes(&self) -> Option<u64> {
        self.package.as_ref().map(|p| p.bytes)
    }

    pub async fn download(&self, dir: &Path, progress: &Progress) -> Result<Installer> {
        if progress.cancelled() {
            return Err(CANCELLED);
        }
        let package = self.package.as_ref().ok_or(INVALID)?;
        tokio::select! {
            value = package.fetch(dir,progress) => value,
            _ = async {
                while !progress.cancelled() {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                }
            } => Err(CANCELLED),
        }
    }
}

fn download_error(error: reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "下载超时，请检查网络或前往 GitHub 下载"
    } else {
        DOWNLOAD
    }
}

impl Package {
    async fn fetch(&self, dir: &Path, progress: &Progress) -> Result<Installer> {
        let path = dir.join("updates");
        fs::create_dir_all(&path).map_err(|_| DISK)?;
        let dest = path.join(&self.cache_name);
        if dest.exists() && self.verify_file(&dest).is_ok() {
            return Ok(Installer {
                path: dest,
                package: self.clone(),
            });
        }
        let client = Client::builder()
            .https_only(true)
            .user_agent(AGENT)
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(90))
            .timeout(Duration::from_secs(900))
            .redirect(Policy::custom(|a| {
                if catalog::github_asset_redirect(
                    a.previous(),
                    a.url(),
                    "/yankoqiu/light-dict/releases/download/",
                ) {
                    a.follow()
                } else {
                    a.stop()
                }
            }))
            .build()
            .map_err(download_error)?;
        let mut response = client.get(&self.url).send().await.map_err(download_error)?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(DOWNLOAD);
        }
        if response.content_length().is_some_and(|n| n != self.bytes) {
            return Err(MISMATCH);
        }
        let mut temp = tempfile::NamedTempFile::new_in(&path).map_err(|_| DISK)?;
        let mut sha = Sha256::new();
        let mut received = 0;
        while let Some(chunk) = response.chunk().await.map_err(download_error)? {
            if progress.cancelled() {
                return Err(CANCELLED);
            }
            received += chunk.len() as u64;
            if received > self.bytes {
                return Err(MISMATCH);
            }
            temp.write_all(&chunk).map_err(|_| DISK)?;
            sha.update(&chunk);
            progress.received.store(received, Ordering::Relaxed);
        }
        catalog::verify(received, self.bytes, sha, &self.sha256).map_err(|_| MISMATCH)?;
        temp.as_file().sync_all().map_err(|_| DISK)?;
        if progress.cancelled() {
            return Err(CANCELLED);
        }
        temp.persist(&dest).map_err(|_| DISK)?;
        Ok(Installer {
            path: dest,
            package: self.clone(),
        })
    }

    fn verify_file(&self, path: &Path) -> Result<File> {
        let metadata = fs::symlink_metadata(path).map_err(|_| MISMATCH)?;
        if !metadata.is_file() || metadata.len() != self.bytes {
            return Err(MISMATCH);
        }
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1); // Keep the verified file read-only through ShellExecute.
        }
        let mut file = options.open(path).map_err(|_| MISMATCH)?;
        let mut sha = Sha256::new();
        let mut len = 0;
        let mut buffer = vec![0u8; 128 * 1024];
        loop {
            let n = file.read(&mut buffer).map_err(|_| MISMATCH)?;
            if n == 0 {
                break;
            }
            len += n as u64;
            if len > self.bytes {
                return Err(MISMATCH);
            }
            sha.update(&buffer[..n]);
        }
        catalog::verify(len, self.bytes, sha, &self.sha256).map_err(|_| MISMATCH)?;
        Ok(file)
    }
}

#[derive(Clone)]
pub struct Installer {
    path: PathBuf,
    package: Package,
}
impl Installer {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(all(feature = "desktop", any(windows, target_os = "macos")))]
mod install;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const WIN: &str = "windows-x64-setup.exe";
    const MAC: &str = "macos-arm64.dmg";

    fn fixture() -> serde_json::Value {
        let asset = |suffix: &str| {
            let name = format!("LightDict-0.10.0-{suffix}");
            json!({"name": name, "size": 3,"state":"uploaded","digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                "browser_download_url":format!("https://github.com/yankoqiu/light-dict/releases/download/v0.10.0/{name}")})
        };
        json!({"tag_name":"v0.10.0","draft":false,"prerelease":false,"assets":[asset(MAC),asset(WIN)]})
    }

    #[test]
    fn only_newer_stable_tags() {
        let mut data = fixture();
        for current in ["0.10.0", "0.11.1", "1.0.0"] {
            assert!(
                parse(data.to_string().as_bytes(), current, Some(WIN))
                    .unwrap()
                    .is_none()
            );
        }
        for key in ["draft", "prerelease"] {
            data[key] = true.into();
            assert!(parse(data.to_string().as_bytes(), "0.9.0", Some(WIN)).is_err());
            data[key] = false.into();
        }
        for tag in [
            "v0.10.1-rc.1",
            "v1.0.0+meta",
            "0.10.2",
            "v1.2.3/other",
            "foo",
        ] {
            data["tag_name"] = tag.into();
            assert!(parse(data.to_string().as_bytes(), "0.9.0", Some(WIN)).is_err());
        }
    }

    #[test]
    fn pins_platform_path_and_digest() {
        for suffix in [MAC, WIN] {
            let rel = parse(fixture().to_string().as_bytes(), "0.9.9", Some(suffix))
                .unwrap()
                .unwrap();
            let pkg = rel.package.unwrap();
            assert!(pkg.url.ends_with(&format!("LightDict-0.10.0-{suffix}")));
            assert_eq!(pkg.cache_name, format!("LightDict-{suffix}"));
        }
        for (key, val) in [
            ("digest", json!(null)),
            ("digest", json!("sha256:bad")),
            ("size", json!(0)),
            ("size", json!(MAX_INSTALLER + 1)),
            ("state", json!("new")),
            ("name", json!("../app.exe")),
            ("browser_download_url", json!("https://example.com/app.exe")),
        ] {
            let mut data = fixture();
            data["assets"][1][key] = val;
            let rel = parse(data.to_string().as_bytes(), "0.9.9", Some(WIN))
                .unwrap()
                .unwrap();
            assert!(rel.bytes().is_none());
        }
    }

    #[tokio::test]
    #[ignore = "Downloads a real release into a temporary directory without opening it"]
    async fn live_release() {
        let dir = tempfile::tempdir().unwrap();
        let rel = check_from("0.3.0").await.unwrap().unwrap();
        let task = Progress::default();
        let installer = rel.download(dir.path(), &task).await.unwrap();
        assert_eq!(Some(task.received()), rel.bytes());
        assert!(installer.package.verify_file(installer.path()).is_ok());
        #[cfg(all(feature = "desktop", any(windows, target_os = "macos")))]
        let _verified = installer.prepare().unwrap();
        eprintln!("Verified {} ({} bytes)", rel.version(), task.received());
    }

    #[tokio::test]
    async fn cancellation_and_cached_installer_integrity() {
        let root = tempfile::tempdir().unwrap();
        let rel = parse(fixture().to_string().as_bytes(), "0.9.9", Some(WIN))
            .unwrap()
            .unwrap();
        let p = Progress::default();
        p.cancel();
        assert!(matches!(
            rel.download(root.path(), &p).await,
            Err(CANCELLED)
        ));
        let pkg = rel.package.as_ref().unwrap();
        let dir = root.path().join("updates");
        fs::create_dir(&dir).unwrap();
        let file = dir.join(&pkg.cache_name);
        fs::write(&file, b"abc").unwrap();
        let installed = rel
            .download(root.path(), &Progress::default())
            .await
            .unwrap();
        assert_eq!(installed.path(), file);
        fs::write(&file, b"abd").unwrap();
        assert!(pkg.verify_file(&file).is_err());
    }
}
