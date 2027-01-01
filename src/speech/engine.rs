//! A worker owns one locale's native engine. Requests and WAV audio only travel
//! over pipes. A locale change, cancellation or 30s of inactivity unloads it.
//! A small, process-local replay buffer survives idle worker shutdown.
mod cache;
use super::{Voice, offline};
use crate::Result;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const FAILED: &str = "Kokoro 合成失败，请检查语音包或缩短文本";
const MAX: usize = 64 * 1024 * 1024;

const IDLE: Duration = Duration::from_secs(30);
static STATE: Mutex<State> = Mutex::new(State {
    worker: None,
    clips: cache::Clips::new(),
});
struct State {
    worker: Option<Worker>,
    clips: cache::Clips,
}
struct Worker {
    child: std::process::Child,
    path: std::path::PathBuf,
    voice: Voice,
    last: Instant,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn unload() -> Result<()> {
    let mut state = STATE.try_lock().map_err(|_| "请在语音合成结束后重试")?;
    state.worker = None;
    state.clips = cache::Clips::new();
    Ok(())
}

fn reap_idle(pid: u32) {
    std::thread::spawn(move || {
        let mut wait = IDLE;
        loop {
            std::thread::sleep(wait);
            let Ok(mut state) = STATE.lock() else { break };
            let Some(worker) = state.worker.as_mut() else {
                break;
            };
            if worker.child.id() != pid {
                break;
            }
            wait = IDLE.saturating_sub(worker.last.elapsed());
            if wait.is_zero() {
                state.worker = None;
                break;
            }
        }
    });
}

fn write_frame(out: &mut impl Write, data: &[u8]) -> io::Result<()> {
    out.write_all(&(data.len() as u32).to_le_bytes())?;
    out.write_all(data)?;
    out.flush()
}
fn read_frame(input: &mut impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut len = [0; 4];
    input.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; len];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub fn synthesize(
    root: &Path,
    text: &str,
    voice: Voice,
    male: bool,
    stop: &AtomicBool,
) -> Result<Vec<u8>> {
    if !offline::installed(root) {
        return Err(offline::MISSING);
    }
    if stop.load(Ordering::Relaxed) || text.trim().is_empty() {
        return Err("已停止朗读");
    }

    request(&offline::folder(root), text, voice, male, stop)
}

fn request(
    path: &Path,
    text: &str,
    voice: Voice,
    male: bool,
    stop: &AtomicBool,
) -> Result<Vec<u8>> {
    let (sid, _) = voice.speaker(male);
    // Check for a replay before starting a worker or changing its voice.
    let mut state = STATE.lock().map_err(|_| FAILED)?;
    if stop.load(Ordering::Relaxed) {
        return Err("已停止朗读");
    }
    if let Some(audio) = state.clips.get(path, sid, text) {
        return Ok(audio);
    }
    let slot = &mut state.worker;
    if slot.as_mut().is_none_or(|w| {
        w.voice != voice || w.path != path || !matches!(w.child.try_wait(), Ok(None))
    }) {
        *slot = None;
        #[cfg(not(test))]
        let exe = std::env::current_exe().map_err(|_| FAILED)?;
        #[cfg(test)]
        let exe = std::env::var_os("LIGHTDICT_TEST_PROGRAM").ok_or(FAILED)?;
        let mut cmd = Command::new(exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let child = cmd
            .arg("--kokoro-worker")
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| FAILED)?;

        reap_idle(child.id());
        *slot = Some(Worker {
            child,
            path: path.to_owned(),
            voice,
            last: Instant::now(),
        });
    }
    let worker = slot.as_mut().ok_or(FAILED)?;
    let mut input = worker.child.stdin.take().ok_or(FAILED)?;
    let mut output = worker.child.stdout.take().ok_or(FAILED)?;
    let (tx, rx) = mpsc::channel();
    let payload = serde_json::to_vec(&(sid, text)).map_err(|_| FAILED)?;
    std::thread::spawn(move || {
        if write_frame(&mut input, &payload).is_ok()
            && let Ok(bytes) = read_frame(&mut output, MAX)
        {
            let _ = tx.send((input, output, bytes));
        }
    });
    let deadline = Instant::now() + Duration::from_secs(120);
    while !stop.load(Ordering::Relaxed) && Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok((input, output, bytes)) if bytes.len() > 44 && bytes.starts_with(b"RIFF") => {
                worker.child.stdin = Some(input);
                worker.child.stdout = Some(output);
                worker.last = Instant::now();
                state.clips.insert(path, sid, text, &bytes);
                return Ok(bytes);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            _ => break,
        }
    }
    *slot = None;
    Err(FAILED)
}

// Layout of SherpaOnnxOfflineTtsConfig, pinned to sherpa-onnx v1.13.8,
// sherpa-onnx/c-api/c-api.h. Only 64-bit platforms are supported. Unused
// model configs are zero-initialized, including their alignment padding.
#[repr(C)]
struct Config {
    vits: [u64; 7],
    threads: i32,
    debug: i32,
    provider: *const c_char,
    matcha: [u64; 7],
    model: *const c_char,
    voices: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    length_scale: f32,
    dict_dir: *const c_char,
    lexicon: *const c_char,
    lang: *const c_char,
    kitten: [u64; 5],
    zipvoice: [u64; 8],
    pocket_paths: [*const c_char; 7],
    pocket_cache: i32,
    supertonic: [*const c_char; 7],
    rule_fsts: *const c_char,
    max_sentences: i32,
    rule_fars: *const c_char,
    silence_scale: f32,
}

#[repr(C)]
struct Audio {
    samples: *const f32,
    n: i32,
    sample_rate: i32,
}

#[cfg(target_pointer_width = "64")]
const _: () =
    assert!(std::mem::offset_of!(Config, rule_fsts) == 416 && std::mem::size_of::<Config>() == 448);

#[cfg(windows)]
fn load(path: &Path) -> Result<*mut c_void> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::*;
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let h = unsafe {
        LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if h.is_null() { Err(FAILED) } else { Ok(h) }
}
#[cfg(windows)]
fn symbol(handle: *mut c_void, name: &CStr) -> Result<*const c_void> {
    unsafe {
        windows_sys::Win32::System::LibraryLoader::GetProcAddress(handle, name.as_ptr().cast())
    }
    .map(|f| f as *const c_void)
    .ok_or(FAILED)
}

#[cfg(target_os = "macos")]
fn load(path: &Path) -> Result<*mut c_void> {
    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    }
    let name = CString::new(path.as_os_str().as_encoded_bytes()).map_err(|_| FAILED)?;
    let h = unsafe { dlopen(name.as_ptr(), 2 | 8) }; // RTLD_NOW | RTLD_GLOBAL
    if h.is_null() { Err(FAILED) } else { Ok(h) }
}
#[cfg(target_os = "macos")]
fn symbol(handle: *mut c_void, name: &CStr) -> Result<*const c_void> {
    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *const c_void;
    }
    let p = unsafe { dlsym(handle, name.as_ptr()) };
    if p.is_null() { Err(FAILED) } else { Ok(p) }
}

fn language(sid: i32) -> Result<Voice> {
    Voice::ALL
        .into_iter()
        .find(|v| [false, true].into_iter().any(|m| v.speaker(m).0 == sid))
        .ok_or(FAILED)
}

pub fn worker() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::args_os().nth(2).ok_or(FAILED)?);
    if !root.is_absolute() {
        return Err(FAILED);
    }
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut engine = None;
    while let Ok(frame) = read_frame(&mut input, 256 * 1024) {
        let (sid, text): (i32, String) = serde_json::from_slice(&frame).map_err(|_| FAILED)?;
        let voice = language(sid)?;
        if engine.is_none() {
            engine = Some(Engine::load(&root, voice)?);
        }
        let active = engine.as_ref().ok_or(FAILED)?;
        if active.voice != voice || text.trim().is_empty() || text.chars().count() > 8192 {
            return Err(FAILED);
        }
        write_frame(&mut output, &active.render(sid, &text)?).map_err(|_| FAILED)?;
    }
    Ok(())
}

type Create = unsafe extern "C" fn(*const Config) -> *const c_void;
type Generate = unsafe extern "C" fn(*const c_void, *const c_char, i32, f32) -> *const Audio;
type Release = unsafe extern "C" fn(*const c_void);

struct Engine {
    voice: Voice,
    raw: *const c_void,
    generate: Generate,
    free: Release,
    destroy: Release,
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            (self.destroy)(self.raw);
        }
    }
}

impl Engine {
    fn load(dir: &Path, voice: Voice) -> Result<Self> {
        offline::verify_libraries(dir)?;
        let libs = offline::runtime()?.libraries;
        // Load using absolute, verified paths, then use relative model paths in
        // this dedicated process so Windows usernames need no ANSI conversion.
        let _ort = load(&dir.join(libs[0].0))?;
        let handle = load(&dir.join(libs.last().ok_or(FAILED)?.0))?;
        std::env::set_current_dir(dir).map_err(|_| FAILED)?;
        // The DLLs are version and digest pinned; these signatures follow the C ABI.
        unsafe {
            let create = std::mem::transmute::<*const c_void, Create>(symbol(
                handle,
                c"SherpaOnnxCreateOfflineTts",
            )?);
            let generate = std::mem::transmute::<*const c_void, Generate>(symbol(
                handle,
                c"SherpaOnnxOfflineTtsGenerate",
            )?);
            let free = std::mem::transmute::<*const c_void, Release>(symbol(
                handle,
                c"SherpaOnnxDestroyOfflineTtsGeneratedAudio",
            )?);
            let destroy = std::mem::transmute::<*const c_void, Release>(symbol(
                handle,
                c"SherpaOnnxDestroyOfflineTts",
            )?);
            let mut cfg: Config = std::mem::zeroed();
            cfg.threads = 2;
            cfg.provider = c"cpu".as_ptr();
            cfg.model = c"model.int8.onnx".as_ptr();
            cfg.voices = c"voices.bin".as_ptr();
            cfg.tokens = c"tokens.txt".as_ptr();
            cfg.data_dir = c"espeak-ng-data".as_ptr();
            cfg.lexicon = if voice == Voice::English(super::Accent::Uk) {
                c"lexicon-zh.txt,lexicon-gb-en.txt"
            } else {
                c"lexicon-zh.txt,lexicon-us-en.txt"
            }
            .as_ptr();
            if voice == Voice::Mandarin {
                cfg.rule_fsts = c"phone-zh.fst,date-zh.fst,number-zh.fst".as_ptr();
            }
            cfg.length_scale = 1.;
            cfg.max_sentences = 1;
            cfg.silence_scale = 1.;
            let engine = create(&cfg);
            if engine.is_null() {
                return Err(FAILED);
            }

            Ok(Self {
                voice,
                raw: engine,
                generate,
                free,
                destroy,
            })
        }
    }

    fn render(&self, sid: i32, text: &str) -> Result<Vec<u8>> {
        let text = CString::new(text).map_err(|_| FAILED)?;
        unsafe {
            let audio = (self.generate)(self.raw, text.as_ptr(), sid, 1.);
            let result = match audio.as_ref() {
                Some(a)
                    if !a.samples.is_null()
                        && a.sample_rate == 24000
                        && (1..=((MAX - 44) / 2) as i32).contains(&a.n) =>
                {
                    Ok(wav(std::slice::from_raw_parts(a.samples, a.n as usize)))
                }
                _ => Err(FAILED),
            };
            if !audio.is_null() {
                (self.free)(audio.cast());
            }
            result
        }
    }
}

fn wav(samples: &[f32]) -> Vec<u8> {
    // Kokoro can prefix short words with hundreds of ms of near-silence.
    // Keep 50 ms before the first quiet onset, including soft consonants.
    let start = samples
        .iter()
        .position(|v| v.abs() >= 0.0015)
        .unwrap_or_default()
        .saturating_sub(1200)
        .min(9600);
    let samples = &samples[start..];
    let size = samples.len() as u32 * 2;
    let mut bytes = Vec::with_capacity(44 + size as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + size).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend_from_slice(&24000u32.to_le_bytes());
    bytes.extend_from_slice(&48000u32.to_le_bytes());
    bytes.extend_from_slice(b"\x02\0\x10\0data");
    bytes.extend_from_slice(&size.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&((sample.clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
    }
    bytes
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires the installed Kokoro pack and a built worker, no sound output"]
fn replay_without_restarting_worker() {
    let root = std::path::PathBuf::from(std::env::var_os("LIGHTDICT_TEST_ROOT").unwrap());
    let voice = Voice::English(super::Accent::Uk);
    let stop = AtomicBool::new(false);
    let start = Instant::now();
    let first = synthesize(&root, "name", voice, false, &stop).unwrap();
    println!("Cold word ready in {:?}", start.elapsed());
    assert!(first.len() > 4800);
    // Let the real idle timer expire, then verify that replay needs no model.
    assert!(STATE.lock().unwrap().worker.is_some());
    std::thread::sleep(IDLE + Duration::from_secs(1));
    assert!(STATE.lock().unwrap().worker.is_none());
    let start = Instant::now();
    let second = synthesize(&root, "name", voice, false, &stop).unwrap();
    println!("Replay ready in {:?}", start.elapsed());
    let restarted = STATE.lock().unwrap().worker.is_some();
    unload().unwrap();
    assert!(!restarted, "replay loaded the entire model a second time");
    assert_eq!(first.len(), second.len());
    assert!(first == second);
}

#[cfg(test)]
#[test]
fn trims_only_leading_silence_and_preserves_the_attack() {
    let mut samples = vec![0.; 9_600];
    samples[4_800] = 0.002;
    samples[5_000] = 0.5;
    let data = wav(&samples);
    assert_eq!(data.len(), 44 + 2 * 6_000);
    assert_eq!(u32::from_le_bytes(data[40..44].try_into().unwrap()), 12_000);
    assert_eq!(&data[44..], &wav(&samples[3_600..])[44..]);
    assert_eq!(wav(&[0.; 32]).len(), 44 + 64);
    assert_eq!(wav(&[0.2; 32]).len(), 44 + 64);
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires a verified local voice pack and the built light-dict executable"]
fn offline_voice_worker() {
    let path = std::path::PathBuf::from(std::env::var_os("LIGHTDICT_TEST_VOICES").unwrap())
        .canonicalize()
        .unwrap();

    for voice in Voice::ALL {
        for male in [false, true] {
            let (_, name) = voice.speaker(male);
            let text = if voice == Voice::Mandarin {
                "你好，欢迎使用轻词。"
            } else if male {
                "hello"
            } else {
                "How are people handling this?"
            };
            let start = Instant::now();
            let bytes = request(&path, text, voice, male, &AtomicBool::new(false)).unwrap();
            assert!(bytes.len() > 4800 && bytes[44..].iter().any(|&b| b != 0));
            println!(
                "{} {name} {} bytes {:?}",
                voice.locale(),
                bytes.len(),
                start.elapsed()
            );
        }
    }
    unload().unwrap();
}
