use super::Apartment;
use crate::{
    Result,
    speech::{Accent, Voice},
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::{
        Core::MediaSource,
        Playback::MediaPlayer,
        SpeechSynthesis::{SpeechSynthesizer, VoiceInformation},
    },
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::{
        Media::Speech::*,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    },
    core::{BSTR, HSTRING, Result as WinResult},
};

const FAILED: &str = "朗读失败，请检查系统语音和声音输出设备";

// Legacy desktop voices and the packs installed in Settings may be visible
// through different APIs. Only combine voices for the exact same locale.
fn modern_voices() -> Vec<VoiceInformation> {
    SpeechSynthesizer::AllVoices()
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn matches_locale(info: &VoiceInformation, voice: Voice) -> bool {
    info.Language()
        .is_ok_and(|lang| lang.to_string().eq_ignore_ascii_case(voice.locale()))
}

fn desktop() -> Option<ISpeechVoice> {
    unsafe { CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER).ok() }
}

fn token(speaker: &ISpeechVoice, voice: Voice) -> Option<ISpeechObjectToken> {
    let language = match voice {
        Voice::English(Accent::Us) => "Language=409",
        Voice::English(Accent::Uk) => "Language=809",
        Voice::Mandarin => "Language=804",
    };
    unsafe {
        speaker
            .GetVoices(&BSTR::from(language), &BSTR::new())
            .ok()?
            .Item(0)
            .ok()
    }
}

pub fn voices() -> Vec<Voice> {
    let Some(_com) = Apartment::new() else {
        return vec![];
    };
    let modern = modern_voices();
    let speaker = desktop();
    Voice::ALL
        .into_iter()
        .filter(|&v| {
            modern.iter().any(|info| matches_locale(info, v))
                || speaker.as_ref().is_some_and(|s| token(s, v).is_some())
        })
        .collect()
}

fn play_stream(text: &str, info: &VoiceInformation, stop: &AtomicBool) -> WinResult<bool> {
    let synth = SpeechSynthesizer::new()?;
    synth.SetVoice(info)?;
    let stream = synth
        .SynthesizeTextToStreamAsync(&HSTRING::from(text))?
        .join()?;
    if stop.load(Ordering::Relaxed) {
        return Ok(true);
    }
    let source = MediaSource::CreateFromStream(&stream, &stream.ContentType()?)?;
    play_source(&source, stop)
}

pub fn play_wav(bytes: &[u8], stop: &AtomicBool) -> Result<()> {
    let _com = Apartment::new().ok_or(FAILED)?;
    let play = || -> WinResult<bool> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
        writer.WriteBytes(bytes)?;
        writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        let source = MediaSource::CreateFromStream(&stream, &HSTRING::from("audio/wav"))?;
        play_source(&source, stop)
    };
    if stop.load(Ordering::Relaxed) || play().unwrap_or(false) {
        Ok(())
    } else {
        Err(FAILED)
    }
}

fn play_source(source: &MediaSource, stop: &AtomicBool) -> WinResult<bool> {
    let player = MediaPlayer::new()?;
    player.CommandManager()?.SetIsEnabled(false)?;
    #[cfg(test)]
    player.SetVolume(0.)?;
    let (tx, rx) = mpsc::channel();
    let ended = tx.clone();
    player.MediaEnded(&TypedEventHandler::new(move |_, _| {
        let _ = ended.send(true);
        Ok(())
    }))?;
    player.MediaFailed(&TypedEventHandler::new(move |_, _| {
        let _ = tx.send(false);
        Ok(())
    }))?;
    player.SetSource(source)?;
    player.Play()?;
    let deadline = Instant::now() + Duration::from_secs(15 * 60);
    let played = loop {
        if stop.load(Ordering::Relaxed) {
            break true;
        }
        if Instant::now() >= deadline {
            break false;
        }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(success) => break success,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => break false,
        }
    };
    let _ = player.Close();
    Ok(played)
}

fn play_desktop(
    speaker: &ISpeechVoice,
    voice: &ISpeechObjectToken,
    text: &str,
    stop: &AtomicBool,
) -> WinResult<()> {
    unsafe {
        speaker.putref_Voice(voice)?;
        #[cfg(test)]
        speaker.SetVolume(0)?;
        speaker.Speak(
            &BSTR::from(text),
            SpeechVoiceSpeakFlags(SPF_IS_NOT_XML.0 | SPF_ASYNC.0),
        )?;
        while !speaker.WaitUntilDone(40)?.as_bool() {
            if stop.load(Ordering::Relaxed) {
                speaker.Speak(&BSTR::new(), SpeechVoiceSpeakFlags(SPF_PURGEBEFORESPEAK.0))?;
                break;
            }
        }
    }
    Ok(())
}

pub fn speak(text: &str, voice: Voice, stop: &AtomicBool) -> Result<()> {
    let _com = Apartment::new().ok_or(FAILED)?;
    let modern = modern_voices()
        .into_iter()
        .find(|v| matches_locale(v, voice));
    if let Some(info) = &modern
        && play_stream(text, info, stop).unwrap_or(false)
    {
        return Ok(());
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let speaker = desktop().ok_or(FAILED)?;
    let token = token(&speaker, voice).ok_or(if modern.is_some() {
        FAILED
    } else {
        voice.missing()
    })?;
    play_desktop(&speaker, &token, text, stop).map_err(|_| FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires Windows speech packs and an audio output device, runs muted"]
    fn installed_voices_play_muted() {
        let _com = Apartment::new().unwrap();
        let available = voices();
        let modern = modern_voices();
        let speaker = desktop().unwrap();
        assert!(!available.is_empty());
        for voice in available {
            let stop = AtomicBool::new(false);
            let text = if voice == Voice::Mandarin {
                "你好。"
            } else {
                "Hello."
            };
            if let Some(info) = modern.iter().find(|v| matches_locale(v, voice)) {
                assert!(play_stream(text, info, &stop).unwrap());
                println!("WinRT {} OK", voice.locale());
            }
            if let Some(token) = token(&speaker, voice) {
                play_desktop(&speaker, &token, text, &stop).unwrap();
                println!("SAPI {} OK", voice.locale());
            }
        }
    }
}
