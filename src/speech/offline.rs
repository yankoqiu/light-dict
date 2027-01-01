//! Optional data and CPU runtime. No downloads occur from the playback path.
use crate::Result;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

const DISK: &str = "无法写入语音包，请检查磁盘空间";
const NET: &str = "下载语音包失败，请检查 GitHub 网络连接后重试";
const INVALID: &str = "语音包校验失败，请重新下载";
pub const MISSING: &str = "请先在「语音服务」下载 Kokoro 语音包";
const VERSION: &str = "kokoro-v1.0-1.13.8";
#[derive(serde::Deserialize)]
struct Model {
    tag: String,
    file: String,
    bytes: u64,
    sha256: String,
}
static MODEL: std::sync::LazyLock<Model> = std::sync::LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/voices.json")).expect("bundled voice manifest")
});
const ESPEAK: &str =
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/espeak-ng-data.zip";
const DATA_SIZE: u64 = 9037020;

pub(super) struct Runtime {
    arch: &'static str,
    size: u64,
    hash: &'static str,
    pub libraries: &'static [(&'static str, &'static str)],
}

pub(super) fn runtime() -> Result<Runtime> {
    use std::env::consts::{ARCH, OS};
    Ok(match (OS, ARCH) {
        ("windows", "x86_64") => Runtime {
            arch: "win-x64-shared-MT-Release",
            size: 8032957,
            hash: "b8eedf41bd6d3779218887b48367bb7a3ece5aaa7667f01f69ee823a12b0a9e7",
            libraries: &[
                (
                    "onnxruntime.dll",
                    "7F66F939A881BAF4F46A2216496798EDF4A1429878B646D12674AA62F27D8A25",
                ),
                (
                    "onnxruntime_providers_shared.dll",
                    "551D0E1FE4C227D8542314BA718D52F4379E0C7BFE729A37C59833A884E27B4D",
                ),
                (
                    "sherpa-onnx-c-api.dll",
                    "300E0C88400903FC4CFC88BE88A8AE587A24CC658653E0E1FD1C2B8DBBC68557",
                ),
            ],
        },
        ("windows", "aarch64") => Runtime {
            arch: "win-arm64-shared-MT-Release",
            size: 7622849,
            hash: "22cd2b2b5e35c1132abc74a91ee77f683645437382617af6a4bd5818b9c509f4",
            libraries: &[
                (
                    "onnxruntime.dll",
                    "968D081836CAD9AF537105F59E34D4997BCA2CE6D78FF39D3E47660620E8A642",
                ),
                (
                    "onnxruntime_providers_shared.dll",
                    "05FB0CC694B0671DB544E77C55C3736D13BE850B8B4045145E982E072E6F938F",
                ),
                (
                    "sherpa-onnx-c-api.dll",
                    "48FC834012DF0874D60282F0575705F133A1130B5A57CDCDCFB848FD42B47439",
                ),
            ],
        },
        ("macos", "aarch64") => Runtime {
            arch: "osx-arm64-shared",
            size: 8773198,
            hash: "ae77050cdae565496059d96f5ab33d77b397a0864282a4e4a26e3b3b3effb948",
            libraries: &[
                (
                    "libonnxruntime.dylib",
                    "3567D114F7299D559993E536D605A6F46D7BC9D2542004ACCC80EE9BF5457F0B",
                ),
                (
                    "libsherpa-onnx-c-api.dylib",
                    "EE098D8B419D49B92101CDE3C970A333B361066EB2D79A11AB480A116552B908",
                ),
            ],
        },
        ("macos", "x86_64") => Runtime {
            arch: "osx-x64-shared",
            size: 10014197,
            hash: "0f88371565a06372889c76266e253abd1b415fcc6f98232cabd968933efb0711",
            libraries: &[
                (
                    "libonnxruntime.dylib",
                    "2BF27180C09E6FD3F407C9AB25205EBF1FF95F2D53BFA35E35409B5849E0AC70",
                ),
                (
                    "libsherpa-onnx-c-api.dylib",
                    "D32EB199B94C076AFEF9CFC42E445C581C0326A72FB2CFDFDC177EBACF9BF38F",
                ),
            ],
        },
        _ => return Err("当前平台没有可用的 Kokoro 运行组件"),
    })
}

pub(super) const SEGMENT_LIMIT: usize = 144;

/// Get the first sentence playing early. Keep longer follow-up segments so
/// normal phrases are not split into many independent utterances.
pub fn segments(mut text: &str) -> impl Iterator<Item = &str> {
    let mut first = true;
    std::iter::from_fn(move || {
        text = text.trim_start();
        if text.is_empty() {
            return None;
        }
        let opening = std::mem::take(&mut first);
        let mut end = text.len().min(if opening { 64 } else { SEGMENT_LIMIT });
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if end < text.len() {
            let head = &text[..end];
            if let Some((i, c)) = head
                .rmatch_indices(['。', '！', '？', '；', '.', '!', '?', ';', '\n'])
                .find(|(i, c)| *c != "." || text[i + 1..].starts_with(char::is_whitespace))
            {
                end = i + c.len();
            } else if text.len() <= SEGMENT_LIMIT {
                end = text.len();
            } else if let Some(i) = head.rfind(char::is_whitespace) {
                end = i;
            }
        }
        let (chunk, rest) = text.split_at(end);
        text = rest;
        Some(chunk.trim_end())
    })
}

pub fn folder(root: &Path) -> PathBuf {
    root.join("voices").join(VERSION)
}

pub fn installed(root: &Path) -> bool {
    let root = folder(root);
    [
        "model.int8.onnx",
        "ready",
        "tokens.txt",
        "voices.bin",
        "lexicon-gb-en.txt",
        "lexicon-us-en.txt",
        "lexicon-zh.txt",
        "espeak-ng-data/phontab",
        "phone-zh.fst",
        "date-zh.fst",
        "number-zh.fst",
    ]
    .iter()
    .all(|name| root.join(name).is_file())
        && runtime().is_ok_and(|r| {
            r.libraries
                .iter()
                .all(|(file, _)| root.join(file).is_file())
        })
}

pub fn download_size() -> u64 {
    MODEL.bytes + DATA_SIZE + runtime().map_or(0, |r| r.size)
}

fn verify(bytes: &[u8], sha: &str) -> Result<()> {
    let actual: String = Sha256::digest(bytes)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect();
    if actual.eq_ignore_ascii_case(sha) {
        Ok(())
    } else {
        Err(INVALID)
    }
}

pub(super) fn verify_libraries(dir: &Path) -> Result<()> {
    for &(name, digest) in runtime()?.libraries {
        let file = dir.join(name);
        let meta = file.symlink_metadata().map_err(|_| INVALID)?;
        if !meta.is_file() || meta.len() > 48 * 1024 * 1024 {
            return Err(INVALID);
        }
        verify(&fs::read(file).map_err(|_| INVALID)?, digest)?;
    }
    Ok(())
}

#[derive(Default)]
pub struct Download {
    pub cancel: AtomicBool,
    pub received: AtomicU64,
    pub result: std::sync::OnceLock<Result<()>>,
}
impl Download {
    fn check(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err("已取消语音包下载")
        } else {
            Ok(())
        }
    }
    async fn fetch(
        &self,
        client: &reqwest::Client,
        url: &str,
        path: &Path,
        size: u64,
        digest: &str,
    ) -> Result<()> {
        self.check()?;
        let mut response = client.get(url).send().await.map_err(|_| NET)?;
        if !response.status().is_success() {
            return Err(NET);
        }
        let mut file = io::BufWriter::new(File::create(path).map_err(|_| DISK)?);
        let mut total = 0;
        let mut sha = Sha256::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| NET)? {
            self.check()?;
            total += chunk.len() as u64;
            if total > size {
                return Err(INVALID);
            }
            file.write_all(&chunk).map_err(|_| DISK)?;
            sha.update(&chunk);
            self.received
                .fetch_add(chunk.len() as u64, Ordering::Relaxed);
        }
        file.flush().map_err(|_| DISK)?;
        crate::catalog::verify(total, size, sha, digest).map_err(|_| INVALID)
    }

    pub async fn install(&self, root: &Path) -> Result<()> {
        self.check()?;
        let rt = runtime()?;
        let model_url = format!(
            "https://github.com/yankoqiu/light-dict-data/releases/download/{}/{}",
            MODEL.tag, MODEL.file
        );
        let prefix = format!("sherpa-onnx-v1.13.8-{}-lib", rt.arch);
        let url = format!(
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/{prefix}.tar.bz2"
        );
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::custom(|r| {
                if r.previous().len() == 1
                    && r.previous()[0].host_str() == Some("github.com")
                    && r.url().scheme() == "https"
                    && r.url().port().is_none()
                    && matches!(
                        r.url().host_str(),
                        Some(
                            "release-assets.githubusercontent.com"
                                | "objects.githubusercontent.com"
                        )
                    )
                {
                    r.follow()
                } else {
                    r.stop()
                }
            }))
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(35))
            .timeout(Duration::from_secs(600))
            .user_agent("LightDict/voices")
            .build()
            .map_err(|_| NET)?;
        let dest = folder(root);
        let parent = dest.parent().ok_or(DISK)?;
        fs::create_dir_all(parent).map_err(|_| DISK)?;
        let tmp = tempfile::tempdir_in(parent).map_err(|_| DISK)?;
        let pack = tmp.path().join("pack");
        fs::create_dir(&pack).map_err(|_| DISK)?;
        for (name, url, size, hash) in [
            ("runtime.tar.bz2", url.as_str(), rt.size, rt.hash),
            (
                "phonemes.zip",
                ESPEAK,
                DATA_SIZE,
                "bc4525eafe31b4e3f5e43aea495f3169e97dd2544f1bbfe95514ce8a61baee39",
            ),
            (
                "model.zip",
                model_url.as_str(),
                MODEL.bytes,
                MODEL.sha256.as_str(),
            ),
        ] {
            let path = tmp.path().join(name);
            self.fetch(&client, url, &path, size, hash).await?;
            self.check()?;
            if name.ends_with(".zip") {
                let mut zip = zip::ZipArchive::new(File::open(path).map_err(|_| DISK)?)
                    .map_err(|_| INVALID)?;
                zip.extract(&pack).map_err(|_| INVALID)?;
            } else {
                extract_libraries(&path, &pack, &prefix, &rt)?;
            }
        }
        verify_libraries(&pack)?;
        if !pack.join("espeak-ng-data/phontab").is_file() || !pack.join("model.int8.onnx").is_file()
        {
            return Err(INVALID);
        }
        fs::write(pack.join("ready"), VERSION).map_err(|_| DISK)?;
        self.check()?;
        // Keep any previous installation usable until all three verified parts are ready.
        let previous = tmp.path().join("previous");
        if dest.exists() {
            fs::rename(&dest, &previous).map_err(|_| DISK)?;
        }
        if fs::rename(&pack, &dest).is_err() {
            let _ = fs::rename(&previous, &dest);
            return Err(DISK);
        }
        Ok(())
    }
}

// Both platforms ship bsdtar. Extract only the pinned CPU libraries.
fn extract_libraries(path: &Path, pack: &Path, prefix: &str, rt: &Runtime) -> Result<()> {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            PathBuf::from(std::env::var_os("SystemRoot").ok_or(DISK)?).join("System32/tar.exe"),
        );
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/tar");
    let ok = cmd
        .arg("-xf")
        .arg(path)
        .arg("-C")
        .arg(pack)
        .arg("--strip-components=2")
        .args(
            rt.libraries
                .iter()
                .map(|(name, _)| format!("{prefix}/lib/{name}")),
        )
        .status()
        .map_err(|_| "无法运行系统 tar 解压语音组件")?;
    if !ok.success() {
        return Err(INVALID);
    }
    Ok(())
}
