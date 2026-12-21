use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const MAX_RECORDING_BYTES: usize = 2 * 1024 * 1024;

pub struct Pending {
    pub result: mpsc::Receiver<Result<(), String>>,
    playing: Arc<AtomicBool>,
}

impl Pending {
    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }
}

pub fn play(cache: PathBuf, term: String, reading: String, ctx: egui::Context) -> Pending {
    let (send, receive) = mpsc::channel();
    let playing = Arc::new(AtomicBool::new(false));
    let flag = playing.clone();
    thread::spawn(move || {
        let result = pronounce(&cache, &term, &reading, || {
            flag.store(true, Ordering::Relaxed);
            ctx.request_repaint();
        });
        let _ = send.send(result);
        ctx.request_repaint();
    });
    Pending {
        result: receive,
        playing,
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

fn read_recording(path: &Path) -> Option<Vec<u8>> {
    let metadata = fs::metadata(path).ok()?;
    if metadata.len() == 0 || metadata.len() > MAX_RECORDING_BYTES as u64 {
        return None;
    }
    fs::read(path).ok()
}

fn cache_recording(cache: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(cache)?;
    let mut file = tempfile::NamedTempFile::new_in(cache)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

fn pronounce(cache: &Path, term: &str, reading: &str, on_playing: impl Fn()) -> Result<(), String> {
    match play_recording(cache, term, reading, &on_playing) {
        Ok(()) => Ok(()),
        Err(error) => {
            let reading = reading.trim();
            if reading.is_empty() {
                return Err(format!("{error}. No reading for text-to-speech."));
            }
            on_playing();
            speak_reading(reading)
        }
    }
}

fn play_recording(
    cache: &Path,
    term: &str,
    reading: &str,
    on_playing: impl FnOnce(),
) -> Result<(), String> {
    let reading = if reading.is_empty() { term } else { reading };
    let path = cache_path(cache, term, reading);
    let cached = read_recording(&path);
    let needs_cache = cached.is_none();
    let bytes = match cached {
        Some(bytes) => bytes,
        None => download_recording(term, reading)?,
    };
    on_playing();
    play_mp3(&bytes)?;
    if needs_cache {
        // A cache write failure must not prevent pronunciation playback.
        let _ = cache_recording(cache, &path, &bytes);
    }
    Ok(())
}

#[cfg(windows)]
fn speak_reading(reading: &str) -> Result<(), String> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };

    // Pass the reading as data, independently of the PowerShell script.
    let script = r#"
        $ErrorActionPreference = 'Stop'
        Add-Type -AssemblyName System.Speech
        $speaker = New-Object System.Speech.Synthesis.SpeechSynthesizer
        try {
            $culture = [System.Globalization.CultureInfo]::GetCultureInfo('ja-JP')
            $voice = $speaker.GetInstalledVoices($culture) | Where-Object { $_.Enabled } | Select-Object -First 1
            if ($null -eq $voice) { exit 2 }
            $speaker.SelectVoice($voice.VoiceInfo.Name)
            $speaker.Speak($env:KOTOBA_PRONUNCIATION_READING)
        } finally {
            $speaker.Dispose()
        }
    "#;
    let status = Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .env("KOTOBA_PRONUNCIATION_READING", reading)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "Could not start Japanese text-to-speech")?;
    match status.code() {
        Some(0) => Ok(()),
        Some(2) => {
            Err("Install a Japanese speech voice in Windows Settings to use text-to-speech".into())
        }
        _ => Err("Could not play Japanese text-to-speech".into()),
    }
}

#[cfg(not(windows))]
fn speak_reading(_: &str) -> Result<(), String> {
    Err("Japanese text-to-speech requires Windows".into())
}

fn download_recording(term: &str, reading: &str) -> Result<Vec<u8>, String> {
    let search = format!(
        "https://jisho.org/search/{}",
        utf8_percent_encode(term, NON_ALPHANUMERIC)
    );
    let mut response = ureq::get(&search)
        .config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .header("User-Agent", "Kotoba/0.1 (desktop dictionary)")
        .call()
        .map_err(|_| "Could not reach Jisho for pronunciation")?;
    let html = response
        .body_mut()
        .read_to_string()
        .map_err(|_| "Could not read Jisho audio information")?;
    let url = recording_url(&html, term, reading).ok_or("No Jisho recording for this reading")?;
    let mut response = ureq::get(&url)
        .config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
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
fn play_mp3(bytes: &[u8]) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn mciSendStringW(command: *const u16, result: *mut u16, len: u32, callback: usize) -> u32;
    }

    fn command(text: &[u16]) -> u32 {
        unsafe { mciSendStringW(text.as_ptr(), std::ptr::null_mut(), 0, 0) }
    }
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    let mut file = tempfile::Builder::new()
        .suffix(".mp3")
        .tempfile()
        .map_err(|_| "Could not prepare pronunciation audio")?;
    file.write_all(bytes)
        .map_err(|_| "Could not save pronunciation audio")?;
    let path = file.into_temp_path();
    let open: Vec<u16> = "open \""
        .encode_utf16()
        .chain(path.as_os_str().encode_wide())
        .chain("\" type mpegvideo alias kotoba_audio".encode_utf16())
        .chain(Some(0))
        .collect();
    if command(&open) != 0 {
        return Err("Could not open pronunciation audio".into());
    }
    let result = command(&wide("play kotoba_audio wait"));
    command(&wide("close kotoba_audio"));
    if result != 0 {
        return Err("Could not play pronunciation audio".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn play_mp3(_: &[u8]) -> Result<(), String> {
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
        pronounce(cache.path(), "猫", "ねこ", || {}).unwrap();
        assert!(read_recording(&cache_path(cache.path(), "猫", "ねこ")).is_some());
        pronounce(cache.path(), "猫", "ねこ", || {}).unwrap();
    }

    #[test]
    #[ignore = "requires an installed Japanese speech voice and an audio device"]
    #[cfg(windows)]
    fn live_tts_fallback() {
        let cache = tempfile::tempdir().unwrap();
        // This spelling has no dictionary recording; the reading is the
        // Japanese text that must be sent to the speech engine.
        pronounce(cache.path(), "Kotoba fallback test", "なま", || {}).unwrap();
        assert!(
            read_recording(&cache_path(cache.path(), "Kotoba fallback test", "なま")).is_none()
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
