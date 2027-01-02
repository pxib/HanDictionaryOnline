use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::conjugation::InflectionAnalysis;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InflectionMatch {
    pub surface: String,
    pub analyses: Vec<InflectionAnalysis>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Word {
    pub term: String,
    pub reading: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pos: Vec<String>,
    pub meanings: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub jlpt: String,
    #[serde(default)]
    pub common: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inflection: Option<InflectionMatch>,
}

impl Word {
    pub fn classes(&self, spelling: &str) -> u64 {
        let spelling = crate::dictionary::normalize(spelling);
        let tags = if self.pos.is_empty() {
            std::slice::from_ref(&self.kind)
        } else {
            &self.pos
        };
        tags.iter().fold(0, |classes, tag| {
            let tag = crate::dictionary::pos_tag(tag);
            classes
                | crate::conjugation::Class::from_tag(&tag, &spelling)
                    .map_or(0, crate::conjugation::Class::bit)
                | crate::conjugation::advanced::class_from_tag(&tag, &spelling)
                    .map_or(0, crate::conjugation::Class::bit)
        })
    }

    pub fn transitive(&self) -> bool {
        self.pos
            .iter()
            .chain(std::iter::once(&self.kind))
            .any(|tag| crate::dictionary::pos_tag(tag) == "vt")
    }

    pub fn same(&self, other: &Word) -> bool {
        self.term == other.term && self.reading == other.reading
    }
    pub fn merge_inflection(&mut self, other: &Word) {
        let Some(incoming) = &other.inflection else {
            return;
        };
        if let Some(current) = &mut self.inflection
            && current.surface == incoming.surface
        {
            for analysis in &incoming.analyses {
                if !current.analyses.contains(analysis) {
                    current.analyses.push(analysis.clone());
                }
            }
        } else {
            self.inflection = Some(incoming.clone());
        }
        if let Some(found) = &mut self.inflection {
            InflectionAnalysis::deduplicate(&mut found.analyses);
        }
    }
    pub fn matches(&self, q: &str) -> bool {
        self.term.contains(q)
            || self.reading.contains(q)
            || crate::romaji::matches_reading(&self.reading, q)
            || self.meanings.iter().any(|s| s.to_lowercase().contains(q))
    }
    pub fn prioritize_meanings(&mut self, query: &str) {
        let q = query.trim().to_lowercase();
        if q.is_empty()
            || self.term.contains(&q)
            || self.reading.contains(&q)
            || crate::romaji::matches_reading(&self.reading, &q)
        {
            return;
        }
        self.meanings.sort_by_cached_key(|meaning| {
            let meaning = meaning.to_lowercase();
            if meaning.match_indices(&q).any(|(start, matched)| {
                let end = start + matched.len();
                !meaning[..start].ends_with(char::is_alphanumeric)
                    && !meaning[end..].starts_with(char::is_alphanumeric)
            }) {
                0
            } else if meaning.contains(&q) {
                1
            } else {
                2
            }
        });
    }
    pub fn new(term: &str, reading: &str, meaning: &str, kind: &str) -> Self {
        Self {
            term: term.into(),
            reading: reading.into(),
            kind: kind.into(),
            pos: Vec::new(),
            meanings: vec![meaning.into()],
            jlpt: String::new(),
            common: false,
            inflection: None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct List {
    pub name: String,
    pub words: Vec<Word>,
}

#[derive(Serialize, Deserialize)]
pub struct Library {
    #[serde(default)]
    pub handwriting: crate::handwriting::Profile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sentences: Vec<crate::sentences::Pinned>,
    #[serde(default)]
    pub learning: crate::learning::Learning,
    pub lists: Vec<List>,
    pub recent: Vec<(String, Vec<Word>)>,
    pub quizzes: u32,
    pub correct: u32,
    pub answered: u32,
    #[serde(default = "enabled_by_default")]
    pub show_romaji: bool,
    #[serde(default)]
    pub automatic_check: bool,
    #[serde(default = "enabled_by_default")]
    pub animations: bool,
    #[serde(default)]
    pub tts_layers: crate::audio::TtsLayers,
}

fn enabled_by_default() -> bool {
    true
}

pub fn storage_path() -> PathBuf {
    directories::ProjectDirs::from("", "", "Kotoba")
        .map(|d| d.data_local_dir().join("library.json"))
        .unwrap_or_else(|| PathBuf::from("library.json"))
}
impl Library {
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => {
                let mut saved: Self = serde_json::from_slice(&bytes)?;
                if saved.sentences.iter().any(|p| !p.example.valid()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Missing sentence or translation",
                    ));
                }
                let words = saved
                    .lists
                    .iter()
                    .flat_map(|l| &l.words)
                    .chain(saved.recent.iter().flat_map(|r| &r.1))
                    .chain(saved.sentences.iter().map(|p| &p.word));
                for word in words {
                    if word.term.trim().is_empty()
                        || word.meanings.first().is_none_or(|m| m.trim().is_empty())
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Missing term or definition",
                        ));
                    }
                }
                for word in saved
                    .lists
                    .iter_mut()
                    .flat_map(|list| &mut list.words)
                    .chain(saved.recent.iter_mut().flat_map(|(_, words)| words))
                {
                    if let Some(found) = &mut word.inflection {
                        InflectionAnalysis::deduplicate(&mut found.analyses);
                    }
                }
                Ok(saved)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&serde_json::to_vec_pretty(self)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
    pub fn remember(&mut self, query: &str, words: &[Word]) {
        // Refresh JLPT metadata in saved vocabulary and other cached searches.
        for saved in self
            .lists
            .iter_mut()
            .flat_map(|list| &mut list.words)
            .chain(self.recent.iter_mut().flat_map(|(_, words)| words))
        {
            if let Some(level) = words
                .iter()
                .filter(|word| word.same(saved) && !word.jlpt.is_empty())
                .map(|word| &word.jlpt)
                .max()
            {
                saved.jlpt.clone_from(level);
            }
        }
        self.recent.retain(|(s, _)| !s.eq_ignore_ascii_case(query));
        self.recent.insert(0, (query.into(), words.to_vec()));
        self.recent.truncate(30);
    }
    pub fn local(&self, query: &str) -> Vec<Word> {
        static STARTERS: std::sync::LazyLock<Vec<Word>> = std::sync::LazyLock::new(|| {
            Library::default()
                .lists
                .into_iter()
                .flat_map(|list| list.words)
                .collect()
        });
        static FEATURED: std::sync::LazyLock<Vec<Feature>> = std::sync::LazyLock::new(featured);
        let q = query.trim().to_lowercase();
        if let Some((_, words)) = self.recent.iter().find(|(s, _)| s.to_lowercase() == q) {
            return words.clone();
        }
        let mut out = Vec::new();
        for word in self
            .lists
            .iter()
            .flat_map(|l| &l.words)
            .chain(STARTERS.iter())
            .chain(FEATURED.iter().map(|f| &f.0))
            .chain(self.recent.iter().flat_map(|r| &r.1))
        {
            if word.matches(&q) && !out.iter().any(|w: &Word| w.same(word)) {
                let mut word = word.clone();
                word.inflection = None;
                out.push(word);
            }
        }
        for word in crate::reference::local_matches(&q) {
            if !out.iter().any(|w| w.same(&word)) {
                out.push(word);
            }
        }
        out.sort_by_cached_key(|w| {
            (
                w.term != q,
                w.reading != q && !crate::romaji::matches_reading_exact(&w.reading, &q),
            )
        });
        out.truncate(20);
        out
    }
    pub fn add(&mut self, index: usize, mut word: Word) -> bool {
        let words = &mut self.lists[index].words;
        if words.iter().any(|w| w.same(&word)) {
            return false;
        }
        word.inflection = None;
        words.insert(0, word);
        true
    }
    pub fn available(&self, name: &str, except: Option<usize>) -> bool {
        !name.trim().is_empty()
            && !self.lists.iter().enumerate().any(|(i, l)| {
                Some(i) != except && l.name.to_lowercase() == name.trim().to_lowercase()
            })
    }
}

pub(crate) fn bundled_words(text: &str) -> impl Iterator<Item = Word> + '_ {
    text.lines().map(|line| {
        let parts: Vec<_> = line.split('\t').collect();
        Word::new(parts[0], parts[1], parts[2], parts[3])
    })
}

impl Default for Library {
    fn default() -> Self {
        let groups = [
            ("Everyday Japanese", include_str!("../assets/everyday.tsv")),
            ("Food & drink", include_str!("../assets/food.tsv")),
            ("Travel essentials", include_str!("../assets/travel.tsv")),
        ];
        let lists = groups
            .into_iter()
            .map(|(name, text)| List {
                name: name.into(),
                words: bundled_words(text).collect(),
            })
            .collect();
        Self {
            lists,
            handwriting: Default::default(),
            sentences: Vec::new(),
            learning: Default::default(),
            recent: vec![],
            quizzes: 0,
            correct: 0,
            answered: 0,
            show_romaji: true,
            automatic_check: false,
            animations: true,
            tts_layers: Default::default(),
        }
    }
}

pub type Feature = (Word, &'static str, &'static str);
pub fn featured() -> Vec<Feature> {
    vec![
        (
            Word::new(
                "木漏れ日",
                "こもれび",
                "Sunlight filtering through the leaves of trees",
                "Noun",
            ),
            "木漏れ日が森の小道を照らしている。",
            "Sunlight filters through the leaves and lights up the forest path.",
        ),
        (
            Word::new("青空", "あおぞら", "Blue sky, clear sky", "Noun"),
            "青空に白い雲が浮かんでいる。",
            "White clouds float in the blue sky.",
        ),
        (
            Word::new(
                "花見",
                "はなみ",
                "Flower viewing, especially cherry blossoms",
                "Noun",
            ),
            "週末に友達と花見に行きます。",
            "This weekend I’m going to see the cherry blossoms with friends.",
        ),
        (
            Word::new(
                "夕焼け",
                "ゆうやけ",
                "The glow of the sky at sunset",
                "Noun",
            ),
            "海の上に夕焼けが広がった。",
            "The evening glow spread across the sea.",
        ),
        (
            Word::new("風鈴", "ふうりん", "Wind chime", "Noun"),
            "窓のそばで風鈴が鳴っている。",
            "A wind chime is ringing by the window.",
        ),
        (
            Word::new("星空", "ほしぞら", "Starry sky", "Noun"),
            "山の上から星空を眺めた。",
            "I gazed at the starry sky from the mountaintop.",
        ),
        (
            Word::new("初雪", "はつゆき", "The first snow of the season", "Noun"),
            "今朝、初雪が降りました。",
            "The first snow of the season fell this morning.",
        ),
        (
            Word::new("紅葉", "もみじ", "Autumn leaves, Japanese maple", "Noun"),
            "庭の紅葉が赤くなった。",
            "The maple leaves in the garden turned red.",
        ),
        (
            Word::new("桜", "さくら", "Cherry blossom, cherry tree", "Noun"),
            "公園の桜が咲きました。",
            "The cherry trees in the park have bloomed.",
        ),
        (
            Word::new("波音", "なみおと", "Sound of waves", "Noun"),
            "波音を聞きながら眠った。",
            "I fell asleep listening to the waves.",
        ),
        (
            Word::new("朝日", "あさひ", "Morning sun", "Noun"),
            "朝日が部屋に差し込んだ。",
            "The morning sun streamed into the room.",
        ),
        (
            Word::new("若葉", "わかば", "Fresh green leaves", "Noun"),
            "若葉が風に揺れている。",
            "The young leaves are swaying in the breeze.",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_lookup_refreshes_saved_jlpt_labels() {
        let mut lib = Library::default();
        let mut old = Word::new("行く", "いく", "My definition", "Verb");
        old.jlpt = "N1".into();
        assert!(lib.add(0, old.clone()));
        lib.remember("go", &[old.clone()]);
        let mut fresh = Word::new("行く", "いく", "to go", "Verb");
        fresh.jlpt = "N5".into();
        lib.remember("行く", &[fresh]);
        assert_eq!(lib.lists[0].words[0].jlpt, "N5");
        assert_eq!(lib.lists[0].words[0].meanings, ["My definition"]);
        assert_eq!(lib.local("go")[0].jlpt, "N5");
        lib.remember("iku", &[Word::new("行く", "いく", "to go", "Verb")]);
        assert_eq!(lib.lists[0].words[0].jlpt, "N5");
    }

    #[test]
    fn matching_meanings_come_first() {
        let mut word = Word::new("嵌める", "はめる", "to fit in", "Verb");
        word.meanings.extend([
            "to fuck up".into(),
            "to have sex with, to fuck".into(),
            "to insert".into(),
        ]);
        word.prioritize_meanings(" FUCK ");
        assert_eq!(
            word.meanings,
            [
                "to fuck up",
                "to have sex with, to fuck",
                "to fit in",
                "to insert"
            ]
        );
        let mut word = Word::new("猫", "ねこ", "cattle", "Noun");
        word.meanings.push("cat".into());
        word.prioritize_meanings("neko");
        assert_eq!(word.meanings[0], "cattle");
        word.prioritize_meanings("cat");
        assert_eq!(word.meanings, ["cat", "cattle"]);
    }
    #[test]
    fn persistence_and_search() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("library.json");
        let mut lib = Library::load(&p).unwrap();
        lib.save(&p).unwrap();
        let mut legacy: serde_json::Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        legacy.as_object_mut().unwrap().remove("show_romaji");
        legacy.as_object_mut().unwrap().remove("automatic_check");
        legacy.as_object_mut().unwrap().remove("animations");
        legacy.as_object_mut().unwrap().remove("tts_layers");
        fs::write(&p, serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert!(Library::load(&p).unwrap().show_romaji);
        assert!(!Library::load(&p).unwrap().automatic_check);
        assert!(Library::load(&p).unwrap().animations);
        assert_eq!(
            Library::load(&p).unwrap().tts_layers,
            crate::audio::TtsLayers::Automatic
        );
        let words = lib.local("komorebi");
        assert_eq!(words[0].term, "木漏れ日");
        assert!(lib.add(1, words[0].clone()));
        assert!(!lib.add(1, words[0].clone()));
        lib.remember("sunlight", &words);
        lib.save(&p).unwrap();
        let copy = Library::load(&p).unwrap();
        assert_eq!(copy.local("Sunlight"), words);
        assert_eq!(copy.lists[1].words[0], words[0]);
        assert!(!copy.available(" FOOD & drink ", None));
        assert!(copy.available("Food & drink", Some(1)));
        fs::write(&p, b"broken").unwrap();
        assert!(Library::load(&p).is_err());
    }
}
