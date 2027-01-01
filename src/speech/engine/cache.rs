//! Only local Kokoro output is eligible. Keep neither credentials nor disk files.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_CLIPS: usize = 64;

struct Clip {
    pack: PathBuf,
    speaker: i32,
    text: String,
    wav: Vec<u8>,
}

pub(super) struct Clips {
    items: VecDeque<Clip>,
    bytes: usize,
}

impl Clips {
    pub const fn new() -> Self {
        Self {
            items: VecDeque::new(),
            bytes: 0,
        }
    }

    pub fn get(&mut self, pack: &Path, speaker: i32, text: &str) -> Option<Vec<u8>> {
        let index = self
            .items
            .iter()
            .position(|c| c.speaker == speaker && c.text == text && c.pack == pack)?;
        let clip = self.items.remove(index)?;
        let bytes = clip.wav.clone();
        self.items.push_back(clip);
        Some(bytes)
    }

    pub fn insert(&mut self, pack: &Path, speaker: i32, text: &str, wav: &[u8]) {
        if wav.len() > MAX_BYTES / 4 || text.len() > super::offline::SEGMENT_LIMIT {
            return;
        }
        while self.bytes + wav.len() > MAX_BYTES || self.items.len() >= MAX_CLIPS {
            let Some(old) = self.items.pop_front() else {
                break;
            };
            self.bytes -= old.wav.len();
        }
        self.bytes += wav.len();
        self.items.push_back(Clip {
            pack: pack.to_owned(),
            speaker,
            text: text.to_owned(),
            wav: wav.to_vec(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_includes_pack_speaker_and_exact_text() {
        let mut clips = Clips::new();
        let pack = Path::new("pack");
        clips.insert(pack, 21, "Name", &[8]);
        assert!(clips.get(pack, 21, "name").is_none());
        assert!(clips.get(pack, 3, "Name").is_none());
        assert!(clips.get(pack, 26, "Name").is_none());
        assert!(clips.get(Path::new("other"), 21, "Name").is_none());
        assert_eq!(clips.get(pack, 21, "Name"), Some(vec![8]));
    }

    #[test]
    fn evicts_least_recent_audio_and_caps_memory() {
        let mut clips = Clips::new();
        let pack = Path::new("pack");
        for i in 0..MAX_CLIPS {
            clips.insert(pack, 21, &i.to_string(), &[1]);
        }
        assert!(clips.get(pack, 21, "0").is_some());
        clips.insert(pack, 21, "new", &[1]);
        assert!(clips.get(pack, 21, "1").is_none());
        assert!(clips.get(pack, 21, "0").is_some());
        let big = vec![0; MAX_BYTES / 4];
        for i in 0..6 {
            clips.insert(pack, 3, &i.to_string(), &big);
        }
        assert_eq!(clips.bytes, MAX_BYTES);
        assert_eq!(clips.items.len(), 4);
        clips.insert(pack, 3, "huge", &vec![0; big.len() + 1]);
        assert!(clips.get(pack, 3, "huge").is_none());
    }
}
