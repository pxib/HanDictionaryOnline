use super::groups;
use super::{Class, PatternForm, PatternMatch, VERBS, to_katakana};
use crate::dictionary::normalize;
use std::{borrow::Cow, collections::HashMap, sync::OnceLock};
use unicode_normalization::UnicodeNormalization;

mod classical;
mod extensions;
mod modern;
mod speech;

pub use classical::class_from_tag;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Modern,
    Kansai,
    Classical,
    Regional,
}

impl Section {
    pub const ALL: [Self; 4] = [Self::Modern, Self::Kansai, Self::Classical, Self::Regional];

    pub fn name(self) -> &'static str {
        match self {
            Self::Modern => "Modern Japanese",
            Self::Kansai => "Kansai Japanese",
            Self::Classical => "Classical Japanese",
            Self::Regional => "Regional Japanese",
        }
    }
}

pub struct Form {
    pub number: usize,
    pub section: Section,
    pub spelling: String,
    pub usage: &'static str,
    pub groups: i32,
    pub expansion: Option<String>,
}

impl Form {
    #[allow(dead_code)]
    pub fn is_honorific_alternative(&self) -> bool {
        matches!(self.number, 53 | 54)
    }
}

pub struct Analysis {
    pub section: Section,
    pub usage: &'static str,
    #[allow(dead_code)]
    pub class: Class,
    pub pattern: Option<PatternMatch>,
    pub attachment: Option<String>,
}

struct Example {
    number: usize,
    section: Section,
    spelling: &'static str,
    usage: &'static str,
}

struct Rule {
    class: Class,
    dictionary_ending: &'static str,
    exact: bool,
    ending: Box<str>,
    attachment_len: usize,
    kana_ending: Option<Box<str>>,
    example: &'static Example,
    groups: i32,
    show_in_chart: bool,
    prefix: &'static str,
    minimum_root_chars: usize,
    repeated: Option<Box<str>>,
    expansion: Option<Box<(&'static str, String)>>,
}

impl Rule {
    fn expand_to(&mut self, grammar: &'static str, expanded: String) {
        self.expansion = Some(Box::new((grammar, expanded)));
    }

    fn applies_to(&self, classes: u64, transitive: bool) -> bool {
        classes & self.class.bit() != 0 && (self.example.number != 82 || transitive)
    }

    fn accepts_root(&self, root: &str) -> bool {
        (!self.exact || root.is_empty()) && root.chars().count() >= self.minimum_root_chars
    }

    fn find_root<'a>(&self, preceding: &'a str) -> Option<&'a str> {
        let row = preceding.strip_prefix(self.prefix).or_else(|| {
            // The honorific prefixes お and ご may both be written 御.
            preceding.strip_prefix('御')
        })?;
        let root = if let Some(between) = &self.repeated {
            let stems = row.len().checked_sub(between.len())?;
            let (first, rest) = row.split_at_checked(stems / 2)?;
            if rest.strip_prefix(between.as_ref())? != first {
                return None;
            }
            first
        } else {
            row
        };
        self.accepts_root(root).then_some(root)
    }
}

struct Inventory {
    rules: &'static [Rule],
    by_ending: Vec<(Cow<'static, str>, usize)>,
    max_ending_len: usize,
}

pub type Matches = HashMap<String, Match>;

#[derive(Default)]
pub struct Match {
    rules: Vec<(&'static Rule, Option<PatternMatch>, Option<String>)>,
}

impl Match {
    pub fn analyses(&self, classes: u64, transitive: bool) -> Vec<Analysis> {
        let mut analyses = Vec::<Analysis>::new();
        for (rule, pattern, attachment) in self
            .rules
            .iter()
            .filter(|(rule, _, _)| rule.applies_to(classes, transitive))
        {
            let Example { section, usage, .. } = *rule.example;
            if !analyses.iter().any(|analysis| {
                analysis.section == section
                    && analysis.usage == usage
                    && analysis.pattern == *pattern
                    && analysis.attachment == *attachment
            }) {
                analyses.push(Analysis {
                    section,
                    usage,
                    class: rule.class,
                    pattern: pattern.clone(),
                    attachment: attachment.clone(),
                });
            }
        }
        analyses
    }
}

pub fn forms(spelling: &str, classes: u64, transitive: bool) -> Vec<Form> {
    if classes == 0 {
        return Vec::new();
    }
    let spelling: String = spelling.nfkc().collect();
    let normalized = normalize(&spelling);
    let katakana = spelling.ends_with(|ch| matches!(ch, 'ァ'..='ヶ'));
    let phonetic = normalized
        .chars()
        .all(|ch| matches!(ch, 'ぁ'..='ゖ' | 'ー'));
    let mut forms = Vec::<Form>::new();
    for rule in inventory()
        .rules
        .iter()
        .filter(|rule| rule.show_in_chart && rule.applies_to(classes, transitive))
    {
        let Some(root) = normalized.strip_suffix(rule.dictionary_ending) else {
            continue;
        };
        if !rule.accepts_root(root) {
            continue;
        }
        let prefix_end = spelling
            .char_indices()
            .rev()
            .nth(rule.dictionary_ending.chars().count())
            .map_or(0, |(i, ch)| i + ch.len_utf8());
        let ending = if phonetic {
            rule.kana_ending.as_deref().unwrap_or(&rule.ending)
        } else {
            &rule.ending
        };
        let ending = if katakana
            && !rule.exact
            && !matches!(rule.class, Class::SuruNoun | Class::NaAdjective)
        {
            to_katakana(ending)
        } else {
            ending.to_owned()
        };
        let prefix = &spelling[..prefix_end];
        let spelling = if let Some(between) = &rule.repeated {
            let between = if katakana && rule.class != Class::SuruNoun {
                to_katakana(between)
            } else {
                between.to_string()
            };
            format!("{prefix}{between}{prefix}{ending}")
        } else {
            format!("{}{prefix}{ending}", rule.prefix)
        };
        let Example {
            section,
            number,
            usage,
            ..
        } = *rule.example;
        forms.push(Form {
            number,
            section,
            spelling,
            usage,
            groups: rule.groups,
            expansion: rule
                .expansion
                .as_deref()
                .map(|(_, tail)| format!("{prefix}{tail}")),
        });
    }
    forms.sort_by_key(|form| form.number);
    let mut unique = Vec::<Form>::with_capacity(forms.len());
    let mut number = 0;
    let mut start = 0;
    for form in forms {
        if form.number != number {
            number = form.number;
            start = unique.len();
        }
        if let Some(existing) = unique[start..]
            .iter_mut()
            .find(|existing| existing.spelling == form.spelling)
        {
            existing.groups |= form.groups;
        } else {
            unique.push(form);
        }
    }
    unique
}

pub(super) fn find(query: &str) -> Matches {
    let inventory = inventory();
    let query = query
        .trim_end_matches(['。', '、', ',', '!', '?'])
        .trim_end();
    let mut matches = Matches::new();
    let first = query.ceil_char_boundary(query.len().saturating_sub(inventory.max_ending_len));
    for start in query[first..]
        .char_indices()
        .map(|(index, _)| first + index)
        .chain([query.len()])
    {
        // Empty stems and lexical exceptions require an actual matching dictionary form.
        let suffix = &query[start..];
        let first = inventory
            .by_ending
            .partition_point(|(s, _)| s.as_ref() < suffix);
        for (ending, index) in &inventory.by_ending[first..] {
            if ending != suffix {
                break;
            }
            let rule = &inventory.rules[*index];
            let Some(root) = rule.find_root(&query[..start]) else {
                continue;
            };
            let base = format!("{root}{}", rule.dictionary_ending);
            if !base.is_empty() && base != query {
                let pattern = rule.expansion.as_deref().map(|(id, tail)| PatternMatch {
                    id,
                    form: PatternForm::Expanded(format!("{root}{tail}")),
                });
                let attachment = (rule.attachment_len != 0)
                    .then(|| format!("{root}{}", &rule.ending[..rule.attachment_len]));
                matches
                    .entry(base)
                    .or_default()
                    .rules
                    .push((rule, pattern, attachment));
            }
        }
    }
    matches
}

fn inventory() -> &'static Inventory {
    static RULES: OnceLock<Box<[Rule]>> = OnceLock::new();
    static INVENTORY: OnceLock<Inventory> = OnceLock::new();
    INVENTORY.get_or_init(|| {
        let rules = RULES.get_or_init(|| {
            let examples = examples();
            // The inventory has about 18,000 rules. Avoid growing through a
            // sequence of multi-megabyte buffers on the first lookup.
            let mut rules = Vec::with_capacity(18_100);
            for &(class, dictionary_ending, polite, negative, past, te) in VERBS {
                modern::build(
                    examples,
                    &mut rules,
                    (class, dictionary_ending, polite, negative, past, te),
                );
            }
            classical::build(examples, &mut rules);
            speech::build(examples, &mut rules);
            rules.into_boxed_slice()
        });
        // Most endings are already normalized. Borrow them from the permanent
        // rules and keep one flat suffix index, ordered by rule number on ties.
        let mut by_ending = Vec::with_capacity(
            rules.len() + rules.iter().filter(|r| r.kana_ending.is_some()).count(),
        );
        let mut max_ending_len = 0;
        for (index, rule) in rules.iter().enumerate() {
            for text in std::iter::once(&*rule.ending).chain(rule.kana_ending.as_deref()) {
                let normalized = normalize(text);
                max_ending_len = max_ending_len.max(normalized.len());
                let key = if normalized == text {
                    Cow::Borrowed(text)
                } else {
                    Cow::Owned(normalized)
                };
                by_ending.push((key, index));
            }
        }
        by_ending.sort_unstable();
        Inventory {
            rules,
            by_ending,
            max_ending_len,
        }
    })
}

fn examples() -> &'static [Example] {
    let mut examples = Vec::new();
    let mut section = None;
    for line in include_str!("../../conjugations.md").lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            section = Section::ALL
                .into_iter()
                .find(|section| heading.starts_with(section.name()));
        }
        let (Some(section), Some(row)) = (section, line.trim().strip_prefix('|')) else {
            continue;
        };
        let mut cells = row.split('|').map(str::trim);
        let Some(Ok(number)) = cells.next().map(str::parse::<usize>) else {
            continue;
        };
        let spelling = cells.next().expect("conjugation spelling");
        let usage = cells.next().expect("conjugation usage");
        assert_eq!(number, examples.len() + 1, "ordered conjugation inventory");
        examples.push(Example {
            number,
            section,
            spelling,
            usage: general_usage(number, usage),
        });
    }
    examples.leak()
}

fn general_usage(number: usize, usage: &'static str) -> &'static str {
    match number {
        82 => "State left by an intentional action (transitive verb)",
        99..=118 => [
            "Expectation",
            "Intention",
            "Schedule",
            "Logical conclusion",
            "Qualified denial",
            "Impossibility",
            "Literary prohibition",
            "Literary purpose",
            "Retrospective obligation",
            "Strong inference",
            "Certainty",
            "Preferable action",
            "Concession",
            "Concession",
            "Concession",
            "General tendency",
            "Admonition",
            "Imminent action",
            "Possibility",
            "Only available option",
        ][number - 99],
        119..=138 => [
            "Start doing",
            "Continue doing",
            "Finish doing",
            "Begin to do",
            "Find oneself unable to do",
            "Risk of an undesirable outcome",
            "Possibility",
            "Impossibility",
            "Fail to do",
            "Miss the opportunity to do",
            "Forget to do",
            "Do again",
            "Become accustomed to doing",
            "Get tired of doing",
            "Absolutely no chance of doing",
            "Difficulty",
            "Negative desire",
            "Past desire",
            "Negative past desire",
            "Conditional desire",
        ][number - 119],
        139..=155 => [
            "Unavoidable action",
            "Literary negative obligation",
            "Concession without doing",
            "Without having done",
            "End up never doing",
            "Unless one does",
            "Cannot avoid doing",
            "Decide against doing",
            "Advice against doing",
            "Remain without doing",
            "Make an effort to avoid doing",
            "Request that someone refrain",
            "Action is unnecessary",
            "Concession without doing",
            "Cessation",
            "Apparent negative",
            "Negative conditional",
        ][number - 139],
        156..=188 => [
            "Humbly receive a favor",
            "Honorific favor",
            "Polite request",
            "Casual request",
            "Want to try doing",
            "Invitation to try doing",
            "Tried doing",
            "Completed action or regret",
            "Want to finish or do completely",
            "Apparent completion",
            "Acted in preparation",
            "Casual preparation",
            "Casual past preparation",
            "Past ongoing action or state",
            "Negative ongoing action or state",
            "Past negative state",
            "Conditional ongoing action or state",
            "Casual ongoing action or state",
            "Casual past ongoing action or state",
            "Repeated or exclusive action",
            "Provided the action has been done",
            "Emphasis on doing",
            "Unless one tries doing",
            "Want someone to do it",
            "Cannot get someone to do it",
            "Attempt",
            "Past attempt",
            "No attempt",
            "Intention",
            "Imminent action or attempt",
            "Regardless of whether one does",
            "Even if one does",
            "Even if one wants to do it",
        ][number - 156],
        189..=198 => [
            "Negative",
            "Negative past",
            "Potential negative (usage varies by region)",
            "Obligation",
            "Action is unnecessary",
            "Prohibition",
            "Completed action or regret",
            "Ongoing action or state",
            "Honorific",
            "Imperative",
        ][number - 189],
        206 => "Variant of the auxiliary む",
        210 | 231 => "Desire",
        211 => "Hypothetical condition",
        212 => "Without doing",
        224 => "Condition upon completion",
        225 => "Completion with realization",
        237 => "Obligation, possibility, or conjecture",
        240 => "Prohibition",
        241 => "Negative obligation or conjecture",
        244 => "Conjecture based on appearances",
        246 => "Hearsay or auditory evidence",
        248 => "Inference",
        253 => "Established condition (because or when)",
        254 | 255 => "Concession",
        266 => "Realization about a negative past event",
        267 => "Negative past",
        268 => "Negative conjecture or intention",
        269 => "Negative obligation or conjecture",
        270 => "Negative counterfactual",
        271..=274 => "Emphatic conjecture or intention",
        275 | 276 => "Completed past action",
        277 => "Conjecture about a completed action",
        278 => "Counterfactual completion",
        279 => "Conjecture about a past action",
        280 => "Realization about a past desire",
        281 => "Negative desire",
        282 => "Past obligation or expectation",
        283 => "Past prohibition",
        284 => "Wish to do something oneself",
        285 => "Wish that someone would do something",
        307..=320 => [
            "Respectful action",
            "Respectful action",
            "Respectful action",
            "Elevated honorific",
            "Honorific request construction",
            "Polite honorific request",
            "Humble action",
            "Humble action",
            "Elevated humble action",
            "Humbly receive a favor",
            "Humbly receive permission",
            "Humbly offer a favor",
            "Literary humble expression",
            "Literary honorific",
        ][number - 307],
        321..=350 => [
            "As long as one does",
            "Given that one will do it",
            "Now that one will do it",
            "On the occasion of doing",
            "When doing",
            "No need to do it",
            "Action is unnecessary",
            "Action is unnecessary",
            "Without doing",
            "Without doing",
            "No alternative",
            "No alternative",
            "Whether or not one does it",
            "Immediately upon doing",
            "Whether or not one does it",
            "Not necessarily the case",
            "Even if one did it",
            "Even supposing one did it",
            "Considering the action",
            "Although one did it",
            "Action occurred once or a resulting state continued",
            "State continues after doing",
            "After doing",
            "Ultimately, after doing",
            "The action was worthwhile",
            "Cannot help feeling something",
            "Unless one does it",
            "Not entirely unwilling or unlikely",
            "Action is possible under some circumstances",
            "If one could possibly do it",
        ][number - 321],
        376..=391 => [
            "Negative (Western Japan and elsewhere)",
            "Obligation (Nagasaki and nearby)",
            "Obligation (Western Japan)",
            "Obligation (Chūgoku and elsewhere)",
            "Explanatory negative (Hakata)",
            "Progressive (Western Japan)",
            "Aspect (Western Japan)",
            "Aspect (Chūgoku and Kyushu)",
            "Dialectal honorific past (including Hiroshima)",
            "Intention or conjecture (Tōhoku and parts of Kantō)",
            "Tōhoku pronunciation",
            "Colloquial negative (Eastern Japan)",
            "Obligation in dialectal contexts",
            "Imperative (Chūgoku)",
            "Nagoya and nearby speech",
            "Regional negative past (including Totsukawa)",
        ][number - 376],
        _ => usage,
    }
}

fn kana_suffix(suffix: &str) -> String {
    let mut reading = suffix.to_owned();
    for (kanji, kana) in [
        ("前", "まえ"),
        ("早", "はや"),
        ("方", "かた"),
        ("過", "す"),
        ("行", "い"),
        ("来", "く"),
        ("為", "な"),
        ("参", "まい"),
        ("貰", "もら"),
        ("居", "い"),
        ("置", "お"),
        ("見", "み"),
        ("予定", "よてい"),
        ("違", "ちが"),
        ("決", "き"),
        ("越", "こ"),
        ("始", "はじ"),
        ("続", "つづ"),
        ("終", "お"),
        ("得な", "えな"),
        ("得る", "うる"),
        ("損", "そこ"),
        ("忘", "わす"),
        ("直", "なお"),
        ("慣", "な"),
        ("飽", "あ"),
        ("限", "かぎ"),
        ("頂", "いただ"),
        ("下", "くだ"),
        ("思", "おも"),
        ("給", "たま"),
        ("候", "さぶら"),
        ("侍", "はべ"),
        ("奉", "たてまつ"),
        ("当", "あ"),
        ("際", "さい"),
        ("及", "およ"),
        ("仕方", "しかた"),
        ("否", "いな"),
        ("末", "すえ"),
        ("挙句", "あげく"),
        ("甲斐", "かい"),
        ("遊", "あそ"),
        ("致", "いた"),
        ("申", "もう"),
        ("上", "あ"),
        ("差", "さ"),
        ("駄目", "だめ"),
    ] {
        if reading.contains(kanji) {
            reading = reading.replace(kanji, kana);
        }
    }
    reading
}

fn add_rule<'a>(
    rules: &'a mut Vec<Rule>,
    example: &'static Example,
    class: Class,
    dictionary_ending: &'static str,
    exact: bool,
    base: &str,
    suffix: &str,
) -> &'a mut Rule {
    let ending = format!("{base}{suffix}");
    let reading = format!("{base}{}", kana_suffix(suffix));
    let kana_ending = (reading != ending).then(|| reading.into_boxed_str());
    rules.push(Rule {
        class,
        dictionary_ending,
        exact,
        ending: ending.into_boxed_str(),
        attachment_len: base.len(),
        kana_ending,
        example,
        groups: groups::inventory(example.number),
        show_in_chart: true,
        prefix: "",
        minimum_root_chars: usize::from(
            !exact && matches!(class, Class::Ichidan | Class::Kureru | Class::SuruNoun),
        ),
        repeated: None,
        expansion: None,
    });
    rules.last_mut().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conjugation::groups::Group;

    #[test]
    fn generated_forms_keep_overlapping_groups_and_actual_classical_attachments() {
        use Group::*;
        for (base, class, spelling, section, expected) in [
            (
                "行く",
                Class::Iku,
                "行かなければ",
                Section::Modern,
                Negative.bit() | Conditional.bit(),
            ),
            (
                "行く",
                Class::Iku,
                "行きまして",
                Section::Modern,
                Polite.bit() | TeForm.bit(),
            ),
            (
                "行く",
                Class::Iku,
                "行けへん",
                Section::Kansai,
                Negative.bit() | Potential.bit(),
            ),
            (
                "行く",
                Class::ClassicalYodan,
                "行ける",
                Section::Classical,
                Realis.bit(),
            ),
            (
                "行く",
                Class::ClassicalYodan,
                "行き候ふ",
                Section::Classical,
                Polite.bit() | Continuative.bit(),
            ),
            (
                "する",
                Class::ClassicalSuru,
                "せり",
                Section::Classical,
                Irrealis.bit(),
            ),
            (
                "ある",
                Class::ClassicalRau,
                "あるべし",
                Section::Classical,
                Attributive.bit(),
            ),
        ] {
            let row = forms(base, class.bit(), false)
                .into_iter()
                .find(|row| row.spelling == spelling && row.section == section)
                .unwrap_or_else(|| panic!("missing {spelling}"));
            assert_eq!(row.groups & expected, expected, "{spelling}");
        }
    }

    #[test]
    fn example_inventory_uses_the_same_rules_as_other_verbs() {
        assert_eq!(examples().len(), 408);
        let mut charts = HashMap::new();
        for example in examples() {
            if matches!(example.number, 82 | 220) {
                continue;
            }
            let (base, classes) = match example.number {
                304 => ("食べる", Class::Ichidan.bit()),
                307..=320 => ("読む", Class::GodanMu.bit()),
                346 => ("気になる", Class::GodanRu.bit()),
                408 => ("分かる", Class::GodanRu.bit()),
                _ => ("行く", Class::Iku.bit() | Class::ClassicalYodan.bit()),
            };
            let conjugations = charts
                .entry((base, classes))
                .or_insert_with(|| forms(base, classes, false));
            assert!(
                conjugations.iter().any(|row| {
                    row.number == example.number && row.spelling == example.spelling
                }),
                "missing inventory example {} {}",
                example.number,
                example.spelling
            );
            let matches = find(&normalize(example.spelling));
            assert!(
                matches.get(base).is_some_and(|found| {
                    found.analyses(classes, false).iter().any(|analysis| {
                        analysis.section == example.section && analysis.usage == example.usage
                    })
                }),
                "can't find inventory example {}",
                example.spelling
            );
        }
    }
}
