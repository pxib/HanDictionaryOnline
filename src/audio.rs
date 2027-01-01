use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const MAX_RECORDING_BYTES: usize = 2 * 1024 * 1024;
const MAX_CACHE_BYTES: u64 = 100 * 1024 * 1024;
const EDGE_VOICE: &str = "ja-JP-NanamiNeural";
static MCI_ALIAS_COUNTER: AtomicU64 = AtomicU64::new(1);

#[cfg(windows)]
type ActiveChildSlot = Arc<Mutex<Option<Arc<Mutex<Option<std::process::Child>>>>>>;

#[cfg(windows)]
struct CancelState {
    cancelled: Arc<AtomicBool>,
    active_child: ActiveChildSlot,
}

#[cfg(not(windows))]
struct CancelState {
    cancelled: Arc<AtomicBool>,
}

impl CancelState {
    fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            #[cfg(windows)]
            active_child: Arc::new(Mutex::new(None)),
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    fn stop(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        #[cfg(windows)]
        if let Ok(mut slot) = self.active_child.lock()
            && let Some(child_handle) = slot.take()
            && let Ok(mut guard) = child_handle.lock()
            && let Some(child) = guard.as_mut()
        {
            let _ = child.kill();
        }
    }

    #[cfg(windows)]
    fn set_child(&self, handle: Option<Arc<Mutex<Option<std::process::Child>>>>) {
        if let Ok(mut slot) = self.active_child.lock() {
            *slot = handle;
        }
    }
}

impl Clone for CancelState {
    fn clone(&self) -> Self {
        Self {
            cancelled: Arc::clone(&self.cancelled),
            #[cfg(windows)]
            active_child: Arc::clone(&self.active_child),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TtsLayers {
    #[default]
    Automatic,
    EdgeFirst,
    EdgeOnly,
    JishoOnly,
    WindowsOnly,
}

impl TtsLayers {
    pub const ALL: [Self; 5] = [
        Self::Automatic,
        Self::EdgeFirst,
        Self::EdgeOnly,
        Self::JishoOnly,
        Self::WindowsOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic (Jisho → Edge → Windows)",
            Self::EdgeFirst => "Edge first (Edge → Jisho → Windows)",
            Self::EdgeOnly => "Edge TTS only",
            Self::JishoOnly => "Jisho recordings only",
            Self::WindowsOnly => "Windows TTS only (offline)",
        }
    }

    fn sources(self) -> &'static [Source] {
        use Source::*;
        match self {
            Self::Automatic => &[Jisho, Edge, Windows],
            Self::EdgeFirst => &[Edge, Jisho, Windows],
            Self::EdgeOnly => &[Edge],
            Self::JishoOnly => &[Jisho],
            Self::WindowsOnly => &[Windows],
        }
    }
}

enum Source {
    Jisho,
    Edge,
    Windows,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Utterance {
    Word { term: String, reading: String },
    Sentence(String),
}

pub struct Pending {
    pub result: mpsc::Receiver<Result<(), String>>,
    pub utterance: Utterance,
    playing: Arc<AtomicBool>,
    cancel: CancelState,
}

impl Pending {
    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    pub fn stop(&self) {
        self.cancel.stop();
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn play(
    cache: PathBuf,
    utterance: Utterance,
    layers: TtsLayers,
    ctx: egui::Context,
) -> Pending {
    let (send, receive) = mpsc::channel();
    let playing = Arc::new(AtomicBool::new(false));
    let cancel = CancelState::new();
    let flag = playing.clone();
    let cancel_worker = cancel.clone();
    let request = utterance.clone();
    thread::spawn(move || {
        let (term, reading) = match &request {
            Utterance::Word { term, reading } => (Some(term.as_str()), reading.as_str()),
            Utterance::Sentence(sentence) => (None, sentence.as_str()),
        };
        let result = pronounce(&cache, term, reading, layers, &cancel_worker, || {
            if !cancel_worker.is_cancelled() {
                flag.store(true, Ordering::Relaxed);
                ctx.request_repaint();
            }
        });
        let _ = send.send(result);
        ctx.request_repaint();
    });
    Pending {
        result: receive,
        playing,
        cancel,
        utterance,
    }
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, value) = tag.split_once(&format!(" {name}="))?;
    let quote = value.chars().next()?;
    if !matches!(quote, '\'' | '"') {
        return None;
    }
    value[1..].split_once(quote).map(|(value, _)| value)
}

fn recording_url(html: &str, term: &str, reading: &str) -> Option<String> {
    let id = format!("audio_{term}:{reading}");
    for audio in html.split("<audio").skip(1) {
        let (tag, body) = audio.split_once('>')?;
        if attribute(tag, "id") != Some(id.as_str()) {
            continue;
        }
        let (body, _) = body.split_once("</audio>")?;
        for source in body.split("<source").skip(1) {
            let (tag, _) = source.split_once('>')?;
            if let Some(src) = attribute(tag, "src") {
                let url = if src.starts_with("//") {
                    format!("https:{src}")
                } else {
                    src.to_owned()
                };
                if url.starts_with("https://d1vjc5dkcd3yh2.cloudfront.net/audio/")
                    && url.ends_with(".mp3")
                {
                    return Some(url);
                }
            }
        }
    }
    None
}

fn cache_path(cache: &Path, term: &str, reading: &str) -> PathBuf {
    // Hex encoding preserves exact spelling and reading on case-insensitive
    // filesystems and keeps punctuation out of path components.
    let encode = |text: &str| {
        text.bytes()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    cache.join(format!("{}-{}.mp3", encode(term), encode(reading)))
}

#[cfg(test)]
fn read_recording(path: &Path) -> Option<Vec<u8>> {
    let metadata = fs::metadata(path).ok()?;
    if metadata.len() == 0 || metadata.len() > MAX_RECORDING_BYTES as u64 {
        return None;
    }
    fs::read(path).ok()
}

fn is_valid_cached_file(path: &Path) -> bool {
    fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.len() > 0 && meta.len() <= MAX_RECORDING_BYTES as u64)
}

fn collect_mp3_files(dir: &Path, out: &mut Vec<(PathBuf, u64, std::time::SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_mp3_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"))
            && let Ok(meta) = entry.metadata()
        {
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            out.push((path, meta.len(), modified));
        }
    }
}

pub fn cache_stats(cache: &Path) -> (usize, u64) {
    let mut files = Vec::new();
    collect_mp3_files(cache, &mut files);
    let total = files.iter().map(|(_, len, _)| *len).sum();
    (files.len(), total)
}

pub fn clear_cache(cache: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(cache) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

fn cache_root(dir: &Path) -> &Path {
    // Edge audio lives under <cache>/edge/<voice>; prune from the shared root.
    let mut cur = dir;
    while let Some(name) = cur.file_name().and_then(|s| s.to_str()) {
        if name == EDGE_VOICE || name == "edge" {
            let Some(parent) = cur.parent() else {
                break;
            };
            cur = parent;
        } else {
            break;
        }
    }
    cur
}

fn prune_cache_to(cache: &Path, max_bytes: u64) {
    let mut files = Vec::new();
    collect_mp3_files(cache, &mut files);
    let mut total: u64 = files.iter().map(|(_, len, _)| *len).sum();
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|(_, _, modified)| *modified);
    for (path, len, _) in files {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn cache_recording(cache: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(cache)?;
    let mut file = tempfile::NamedTempFile::new_in(cache)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    prune_cache_to(cache_root(cache), MAX_CACHE_BYTES);
    Ok(())
}

fn pronounce(
    cache: &Path,
    term: Option<&str>,
    reading: &str,
    layers: TtsLayers,
    cancel: &CancelState,
    on_playing: impl Fn(),
) -> Result<(), String> {
    let reading = reading.trim();
    let mut errors = Vec::new();
    for source in layers.sources() {
        if cancel.is_cancelled() {
            return Ok(());
        }
        let result = match source {
            Source::Jisho => match term {
                Some(term) => play_recording(cache, term, reading, cancel, &on_playing),
                None => continue,
            },
            Source::Edge => play_edge(cache, term, reading, cancel, &on_playing),
            Source::Windows if reading.is_empty() => Err("No reading for Windows TTS".into()),
            Source::Windows => {
                on_playing();
                speak_reading(reading, cancel)
            }
        };
        if cancel.is_cancelled() {
            return Ok(());
        }
        match result {
            Ok(()) => return Ok(()),
            Err(error) => errors.push(error),
        }
    }
    if cancel.is_cancelled() {
        Ok(())
    } else if errors.is_empty() {
        Err("Sentence playback requires Edge TTS or Windows TTS".into())
    } else {
        Err(errors.join(". "))
    }
}

fn play_recording(
    cache: &Path,
    term: &str,
    reading: &str,
    cancel: &CancelState,
    on_playing: impl FnOnce(),
) -> Result<(), String> {
    let reading = if reading.is_empty() { term } else { reading };
    let path = cache_path(cache, term, reading);
    play_cached(
        cache,
        &path,
        cancel,
        || download_recording(term, reading),
        on_playing,
    )
}

fn play_edge(
    cache: &Path,
    term: Option<&str>,
    reading: &str,
    cancel: &CancelState,
    on_playing: impl FnOnce(),
) -> Result<(), String> {
    if reading.is_empty() {
        return Err("No reading for Edge TTS".into());
    }
    let cache = cache.join("edge").join(EDGE_VOICE);
    let path = match term {
        Some(term) => cache_path(&cache, term, reading),
        None => sentence_cache_path(&cache, reading),
    };
    play_cached(
        &cache,
        &path,
        cancel,
        || download_edge(reading, cancel),
        on_playing,
    )
}

fn sentence_cache_path(cache: &Path, sentence: &str) -> PathBuf {
    use sha1::{Digest, Sha1};
    // A fixed-length key keeps long Japanese sentences within Windows filename limits.
    cache.join(format!(
        "sentence-{:x}.mp3",
        Sha1::digest(sentence.as_bytes())
    ))
}

fn download_edge(reading: &str, cancel: &CancelState) -> Result<Vec<u8>, String> {
    use msedge_tts::tts::{
        SpeechConfig,
        stream::{SynthesizedResponse, tokio_runtime::msedge_tts_split_async},
    };

    static RUNTIME: LazyLock<Result<Mutex<tokio::runtime::Runtime>, String>> = LazyLock::new(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(Mutex::new)
            .map_err(|_| "Could not start Edge TTS".to_owned())
    });
    let runtime = RUNTIME
        .as_ref()
        .map_err(Clone::clone)?
        .lock()
        .map_err(|_| "Could not acquire Edge TTS runtime".to_owned())?;
    let config = SpeechConfig {
        voice_name: "Microsoft Server Speech Text to Speech Voice (ja-JP, NanamiNeural)".into(),
        audio_format: "audio-24khz-48kbitrate-mono-mp3".into(),
        pitch: 0,
        rate: 0,
        volume: 0,
    };
    // The client inserts text into SSML, so escape dictionary text as XML data.
    let reading = reading
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let audio = runtime
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(12), async {
                let (mut sender, mut receiver) = msedge_tts_split_async()
                    .await
                    .map_err(|error| format!("Edge TTS: {error}"))?;
                sender
                    .send(&reading, &config)
                    .await
                    .map_err(|error| format!("Edge TTS: {error}"))?;
                let mut audio = Vec::new();
                while receiver.can_read().await {
                    if cancel.is_cancelled() {
                        return Ok(Vec::new());
                    }
                    match receiver
                        .read()
                        .await
                        .map_err(|error| format!("Edge TTS: {error}"))?
                    {
                        Some(SynthesizedResponse::AudioBytes(bytes)) => {
                            if audio.len() + bytes.len() > MAX_RECORDING_BYTES {
                                return Err("Edge TTS audio is too large".to_owned());
                            }
                            audio.extend_from_slice(&bytes);
                        }
                        Some(_) => {}
                        None => tokio::time::sleep(Duration::from_millis(1)).await,
                    }
                }
                Ok(audio)
            })
            .await
        })
        .map_err(|_| "Edge TTS timed out")??;
    if cancel.is_cancelled() {
        return Ok(Vec::new());
    }
    if audio.is_empty() {
        return Err("Edge TTS returned no audio".into());
    }
    Ok(audio)
}

fn play_cached(
    cache: &Path,
    path: &Path,
    cancel: &CancelState,
    download: impl FnOnce() -> Result<Vec<u8>, String>,
    on_playing: impl FnOnce(),
) -> Result<(), String> {
    if is_valid_cached_file(path) {
        if cancel.is_cancelled() {
            return Ok(());
        }
        on_playing();
        return play_mp3_file(path, cancel);
    }
    let bytes = download()?;
    if cancel.is_cancelled() {
        return Ok(());
    }
    if cache_recording(cache, path, &bytes).is_ok() {
        on_playing();
        return play_mp3_file(path, cancel);
    }
    on_playing();
    play_mp3(&bytes, cancel)
}

#[cfg(windows)]
fn speak_reading(reading: &str, cancel: &CancelState) -> Result<(), String> {
    use std::{
        io::{BufRead, BufReader},
        os::windows::process::CommandExt,
        process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    };

    struct SpeechWorker {
        child: Arc<Mutex<Option<Child>>>,
        stdin: ChildStdin,
        stdout: BufReader<ChildStdout>,
    }

    impl Drop for SpeechWorker {
        fn drop(&mut self) {
            if let Ok(mut guard) = self.child.lock()
                && let Some(mut child) = guard.take()
            {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    fn spawn_worker() -> Result<SpeechWorker, String> {
        let script = r#"
            $ErrorActionPreference = 'Stop'
            [Console]::InputEncoding = [System.Text.UTF8Encoding]::new($false)
            [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
            Add-Type -AssemblyName System.Speech
            $speaker = New-Object System.Speech.Synthesis.SpeechSynthesizer
            try {
                $culture = [System.Globalization.CultureInfo]::GetCultureInfo('ja-JP')
                $voice = $speaker.GetInstalledVoices($culture) | Where-Object { $_.Enabled } | Select-Object -First 1
                if ($null -eq $voice) {
                    [Console]::Out.WriteLine('NO_VOICE')
                    [Console]::Out.Flush()
                    exit 2
                }
                $speaker.SelectVoice($voice.VoiceInfo.Name)
                [Console]::Out.WriteLine('READY')
                [Console]::Out.Flush()
                while ($null -ne ($line = [Console]::In.ReadLine())) {
                    if ($line.Length -gt 0) {
                        $speaker.Speak($line)
                    }
                    [Console]::Out.WriteLine('DONE')
                    [Console]::Out.Flush()
                }
            } finally {
                $speaker.Dispose()
            }
        "#;
        let mut child = Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                script,
            ])
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Could not start Japanese text-to-speech")?;
        let stdin = child
            .stdin
            .take()
            .ok_or("Could not connect to Japanese text-to-speech")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("Could not connect to Japanese text-to-speech")?;
        let mut stdout = BufReader::new(stdout);
        let mut status = String::new();
        stdout
            .read_line(&mut status)
            .map_err(|_| "Could not start Japanese text-to-speech")?;
        match status.trim() {
            "READY" => Ok(SpeechWorker {
                child: Arc::new(Mutex::new(Some(child))),
                stdin,
                stdout,
            }),
            "NO_VOICE" => {
                let _ = child.wait();
                Err("Install a Japanese speech voice in Windows Settings to use text-to-speech"
                    .into())
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                Err("Could not play Japanese text-to-speech".into())
            }
        }
    }

    static WORKER: LazyLock<Mutex<Option<SpeechWorker>>> = LazyLock::new(|| Mutex::new(None));
    let sanitized = reading.replace(['\r', '\n'], " ");
    let mut slot = WORKER
        .lock()
        .map_err(|_| "Could not access Japanese text-to-speech".to_owned())?;
    for attempt in 0..2 {
        if cancel.is_cancelled() {
            return Ok(());
        }
        if slot.is_none() {
            *slot = Some(spawn_worker()?);
        }
        let worker = slot.as_mut().unwrap();
        cancel.set_child(Some(Arc::clone(&worker.child)));
        let spoke = (|| -> std::io::Result<bool> {
            writeln!(worker.stdin, "{sanitized}")?;
            worker.stdin.flush()?;
            let mut reply = String::new();
            let read = worker.stdout.read_line(&mut reply)?;
            Ok(read > 0 && reply.trim() == "DONE")
        })();
        cancel.set_child(None);
        if cancel.is_cancelled() {
            *slot = None;
            return Ok(());
        }
        match spoke {
            Ok(true) => return Ok(()),
            _ if attempt == 0 => {
                // Recycle a dead worker once (e.g. killed by a prior cancel).
                *slot = None;
            }
            _ => {
                *slot = None;
                return Err("Could not play Japanese text-to-speech".into());
            }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn speak_reading(_: &str, _: &CancelState) -> Result<(), String> {
    Err("Japanese text-to-speech requires Windows".into())
}

fn download_recording(term: &str, reading: &str) -> Result<Vec<u8>, String> {
    let search = format!(
        "https://jisho.org/search/{}",
        utf8_percent_encode(term, NON_ALPHANUMERIC)
    );
    let mut response = crate::dictionary::http_agent()
        .get(&search)
        .call()
        .map_err(|_| "Could not reach Jisho for pronunciation")?;
    let html = response
        .body_mut()
        .read_to_string()
        .map_err(|_| "Could not read Jisho audio information")?;
    let url = recording_url(&html, term, reading).ok_or("No Jisho recording for this reading")?;
    let mut response = crate::dictionary::http_agent()
        .get(&url)
        .call()
        .map_err(|_| "Could not download pronunciation")?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_RECORDING_BYTES as u64)
        .read_to_vec()
        .map_err(|_| "Could not read pronunciation audio".to_owned())
}

#[cfg(windows)]
fn play_mp3_file(path: &Path, cancel: &CancelState) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn mciSendStringW(command: *const u16, result: *mut u16, len: u32, callback: usize) -> u32;
    }

    fn command(text: &[u16]) -> u32 {
        unsafe { mciSendStringW(text.as_ptr(), std::ptr::null_mut(), 0, 0) }
    }
    fn query(text: &[u16]) -> Option<String> {
        let mut buf = [0u16; 32];
        let code = unsafe { mciSendStringW(text.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, 0) };
        if code != 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    if cancel.is_cancelled() {
        return Ok(());
    }
    let alias = format!(
        "kotoba_audio_{}",
        MCI_ALIAS_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let open: Vec<u16> = "open \""
        .encode_utf16()
        .chain(path.as_os_str().encode_wide())
        .chain(format!("\" type mpegvideo alias {alias}").encode_utf16())
        .chain(Some(0))
        .collect();
    if command(&open) != 0 {
        return Err("Could not open pronunciation audio".into());
    }
    let close_cmd = wide(&format!("close {alias}"));
    let start_code = command(&wide(&format!("play {alias}")));
    if start_code != 0 {
        command(&close_cmd);
        return Err("Could not play pronunciation audio".into());
    }
    let status_cmd = wide(&format!("status {alias} mode"));
    while !cancel.is_cancelled() {
        let Some(mode) = query(&status_cmd) else {
            break;
        };
        if !mode.trim().eq_ignore_ascii_case("playing") {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    if cancel.is_cancelled() {
        command(&wide(&format!("stop {alias}")));
    }
    command(&close_cmd);
    Ok(())
}

#[cfg(windows)]
fn play_mp3(bytes: &[u8], cancel: &CancelState) -> Result<(), String> {
    let mut file = tempfile::Builder::new()
        .suffix(".mp3")
        .tempfile()
        .map_err(|_| "Could not prepare pronunciation audio")?;
    file.write_all(bytes)
        .map_err(|_| "Could not save pronunciation audio")?;
    play_mp3_file(file.path(), cancel)
}

#[cfg(not(windows))]
fn play_mp3_file(_: &Path, _: &CancelState) -> Result<(), String> {
    Err("Pronunciation playback requires Windows".into())
}

#[cfg(not(windows))]
fn play_mp3(_: &[u8], _: &CancelState) -> Result<(), String> {
    Err("Pronunciation playback requires Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires Jisho network access and an audio device"]
    #[cfg(windows)]
    fn live_pronunciation() {
        let cache = tempfile::tempdir().unwrap();
        pronounce(
            cache.path(),
            Some("猫"),
            "ねこ",
            TtsLayers::JishoOnly,
            &CancelState::new(),
            || {},
        )
        .unwrap();
        assert!(read_recording(&cache_path(cache.path(), "猫", "ねこ")).is_some());
        pronounce(
            cache.path(),
            Some("猫"),
            "ねこ",
            TtsLayers::JishoOnly,
            &CancelState::new(),
            || {},
        )
        .unwrap();
    }

    #[test]
    #[ignore = "requires an installed Japanese speech voice and an audio device"]
    #[cfg(windows)]
    fn live_tts_fallback() {
        let cache = tempfile::tempdir().unwrap();
        // This spelling has no dictionary recording; the reading is the
        // Japanese text that must be sent to the speech engine.
        pronounce(
            cache.path(),
            Some("Kotoba fallback test"),
            "なま",
            TtsLayers::WindowsOnly,
            &CancelState::new(),
            || {},
        )
        .unwrap();
        assert!(
            read_recording(&cache_path(cache.path(), "Kotoba fallback test", "なま")).is_none()
        );
    }

    #[test]
    #[ignore = "requires Edge TTS network access"]
    fn live_edge_tts() {
        let audio = download_edge("ねこ", &CancelState::new()).unwrap();
        assert!(!audio.is_empty());
    }

    #[test]
    #[ignore = "requires Edge TTS network access and an audio device"]
    #[cfg(windows)]
    fn live_edge_playback() {
        let cache = tempfile::tempdir().unwrap();
        pronounce(
            cache.path(),
            Some("猫"),
            "ねこ",
            TtsLayers::EdgeOnly,
            &CancelState::new(),
            || {},
        )
        .unwrap();
        let path = cache_path(&cache.path().join("edge").join(EDGE_VOICE), "猫", "ねこ");
        assert!(read_recording(&path).is_some());
        pronounce(
            cache.path(),
            Some("猫"),
            "ねこ",
            TtsLayers::EdgeOnly,
            &CancelState::new(),
            || {},
        )
        .unwrap();
    }

    #[test]
    fn sentence_cache_and_jisho_only() {
        let cache = tempfile::tempdir().unwrap();
        let sentence = "さくらんぼは六月か七月に熟す。".repeat(20);
        let path = sentence_cache_path(cache.path(), &sentence);
        assert!(path.file_name().unwrap().len() < 100);
        assert_ne!(path, sentence_cache_path(cache.path(), "別の文"));
        assert!(
            pronounce(
                cache.path(),
                None,
                &sentence,
                TtsLayers::JishoOnly,
                &CancelState::new(),
                || panic!("unexpected playback")
            )
            .is_err()
        );
    }

    #[test]
    #[ignore = "requires Edge TTS network access and an audio device"]
    #[cfg(windows)]
    fn live_sentence_playback() {
        let cache = tempfile::tempdir().unwrap();
        let sentence = "さくらんぼは六月か七月に熟す。";
        pronounce(
            cache.path(),
            None,
            sentence,
            TtsLayers::Automatic,
            &CancelState::new(),
            || {},
        )
        .unwrap();
        let path = sentence_cache_path(&cache.path().join("edge").join(EDGE_VOICE), sentence);
        assert!(read_recording(&path).is_some());
        pronounce(
            cache.path(),
            None,
            sentence,
            TtsLayers::EdgeOnly,
            &CancelState::new(),
            || {},
        )
        .unwrap();
    }

    #[test]
    fn cache_stats_prune_clear_and_cancel() {
        let cache = tempfile::tempdir().unwrap();
        assert_eq!(cache_stats(cache.path()), (0, 0));
        let edge_dir = cache.path().join("edge").join(EDGE_VOICE);
        let first = cache_path(cache.path(), "猫", "ねこ");
        let second = sentence_cache_path(&edge_dir, "猫が走る。");
        cache_recording(cache.path(), &first, b"12345").unwrap();
        thread::sleep(Duration::from_millis(20));
        cache_recording(&edge_dir, &second, b"678901").unwrap();
        assert_eq!(cache_stats(cache.path()), (2, 11));
        prune_cache_to(cache.path(), 6);
        assert_eq!(cache_stats(cache.path()), (1, 6));
        assert!(read_recording(&first).is_none());
        assert!(read_recording(&second).is_some());
        clear_cache(cache.path()).unwrap();
        assert_eq!(cache_stats(cache.path()), (0, 0));

        let cancel = CancelState::new();
        assert!(!cancel.is_cancelled());
        cancel.stop();
        assert!(cancel.is_cancelled());
        assert!(
            pronounce(
                cache.path(),
                Some("猫"),
                "ねこ",
                TtsLayers::JishoOnly,
                &cancel,
                || panic!("cancelled playback should not start")
            )
            .is_ok()
        );
    }

    #[test]
    fn cache_keeps_readings_distinct() {
        let cache = tempfile::tempdir().unwrap();
        let path = cache_path(cache.path(), "生", "なま");
        let other = cache_path(cache.path(), "生", "せい");
        assert!(read_recording(&path).is_none());
        cache_recording(cache.path(), &path, b"recording").unwrap();
        assert_eq!(
            read_recording(&path).as_deref(),
            Some(b"recording".as_slice())
        );
        assert!(read_recording(&other).is_none());
    }

    #[test]
    fn audio_matches_both_spelling_and_reading() {
        let html = r#"<audio id="audio_生:せい"><source src="https://d1vjc5dkcd3yh2.cloudfront.net/audio/first.mp3"></audio>
            <audio id='audio_生:なま'><source src='//d1vjc5dkcd3yh2.cloudfront.net/audio_ogg/second.ogg'><source src='//d1vjc5dkcd3yh2.cloudfront.net/audio/second.mp3'></audio>"#;
        assert_eq!(
            recording_url(html, "生", "なま").as_deref(),
            Some("https://d1vjc5dkcd3yh2.cloudfront.net/audio/second.mp3")
        );
        assert!(recording_url(html, "生", "しょう").is_none());
        assert!(recording_url(html, "性", "せい").is_none());
    }
}
