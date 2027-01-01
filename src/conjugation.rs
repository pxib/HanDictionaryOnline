use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

pub mod advanced;
mod constructions;
mod contractions;
pub mod groups;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Ichidan,
    GodanU,
    GodanKu,
    GodanGu,
    GodanSu,
    GodanTsu,
    GodanNu,
    GodanBu,
    GodanMu,
    GodanRu,
    Iku,
    Aru,
    Honorific,
    GodanUSpecial,
    Suru,
    SuruSpecial,
    SuruNoun,
    Zuru,
    Kuru,
    Adjective,
    Good,
    NaAdjective,
    Kureru,
    ClassicalYodan,
    ClassicalUpperIchidan,
    ClassicalLowerIchidan,
    ClassicalUpperNidan,
    ClassicalLowerNidan,
    ClassicalWauNidan,
    ClassicalEru,
    ClassicalSuru,
    ClassicalKuru,
    ClassicalNau,
    ClassicalRau,
    Kamoshirenai,
}

impl Class {
    pub fn from_tag(tag: &str, form: &str) -> Option<Self> {
        Some(match tag {
            "v1" => Self::Ichidan,
            "v1-s" => Self::Kureru,
            "v5u" => Self::GodanU,
            "v5k" => Self::GodanKu,
            "v5g" => Self::GodanGu,
            "v5s" => Self::GodanSu,
            "v5t" => Self::GodanTsu,
            "v5n" => Self::GodanNu,
            "v5b" => Self::GodanBu,
            "v5m" => Self::GodanMu,
            "v5r" => Self::GodanRu,
            "v5k-s" => Self::Iku,
            "v5r-i" => Self::Aru,
            "v5aru" => Self::Honorific,
            "v5u-s" => Self::GodanUSpecial,
            "vs-i" => Self::Suru,
            "vs-s" => Self::SuruSpecial,
            "vs" => Self::SuruNoun,
            "vz" => Self::Zuru,
            "vk" => Self::Kuru,
            "adj-ix" if form.ends_with("いい") => Self::Good,
            "adj-i" | "adj-ix" => Self::Adjective,
            "adj-na" => Self::NaAdjective,
            "exp" if matches!(form, "かもしれない" | "かも知れない") => {
                Self::Kamoshirenai
            }
            _ => return None,
        })
    }

    pub fn bit(self) -> u64 {
        1 << self as u32
    }
}

pub struct Candidate {
    pub classes: u64,
    pub analysis: InflectionAnalysis,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InflectionAnalysis {
    pub label: String,
    pub chain: Vec<String>,
}

impl InflectionAnalysis {
    pub fn deduplicate(analyses: &mut Vec<Self>) {
        let detailed: Vec<_> = analyses
            .iter()
            .filter(|analysis| analysis.label.ends_with(" · Casual contraction"))
            .cloned()
            .collect();
        analyses.retain(|analysis| {
            let grammar = match analysis.label.as_str() {
                "Casual ongoing action or state" => "Ongoing action or state · Casual contraction",
                "Casual past ongoing action or state" => {
                    "Ongoing action or state · Past · Casual contraction"
                }
                "Casual preparation" => "Preparation · Casual contraction",
                "Casual past preparation" => "Preparation · Past · Casual contraction",
                "Colloquial contraction" => "Casual contraction",
                _ => return true,
            };
            !detailed.iter().any(|full| {
                full.label.ends_with(grammar)
                    && full.chain.first() == analysis.chain.first()
                    && full.chain.last() == analysis.chain.last()
                    && if analysis.label == "Colloquial contraction" {
                        analysis.chain.len() >= 3
                            && full.chain.len() >= 3
                            && analysis.chain[analysis.chain.len() - 2]
                                == full.chain[full.chain.len() - 2]
                    } else {
                        analysis
                            .chain
                            .iter()
                            .skip(1)
                            .take(analysis.chain.len().saturating_sub(2))
                            .all(|form| full.chain.iter().any(|step| step.starts_with(form)))
                    }
            })
        });
    }

    fn push(&mut self, form: &str) {
        if self.chain.last().is_none_or(|last| last != form) {
            self.chain.push(form.to_owned());
        }
    }

    fn append_pattern(&mut self, pattern: &PatternMatch, surface: &str) {
        match &pattern.form {
            PatternForm::Expanded(expanded) => self.push(expanded),
            PatternForm::Construction { verb, ending } => {
                self.push(verb);
                self.push(&format!("{verb}{ending}"));
            }
        }
        self.push(surface);
    }
}

type BaseCandidates = HashMap<String, Vec<Candidate>>;

pub struct Candidates {
    pub by_base: BaseCandidates,
    pub advanced: advanced::Matches,
}

impl Candidates {
    pub fn lookup_terms(&self) -> impl Iterator<Item = &str> {
        self.by_base
            .keys()
            .chain(
                self.advanced
                    .keys()
                    .filter(|key| !self.by_base.contains_key(*key)),
            )
            .map(String::as_str)
    }

    pub fn analyses(
        &self,
        base: &str,
        classes: u64,
        transitive: bool,
        surface: &str,
    ) -> Vec<InflectionAnalysis> {
        let mut analyses = Vec::new();
        for candidate in self
            .by_base
            .get(base)
            .into_iter()
            .flatten()
            .filter(|row| row.classes & classes != 0)
        {
            // A shared ichidan ending represents two valid grammatical readings.
            if candidate.analysis.label.starts_with("Potential or passive") {
                for label in ["Potential", "Passive"] {
                    let mut analysis = candidate.analysis.clone();
                    analysis.label = analysis.label.replacen("Potential or passive", label, 1);
                    if !analyses.contains(&analysis) {
                        analyses.push(analysis);
                    }
                }
            } else if !analyses.contains(&candidate.analysis) {
                analyses.push(candidate.analysis.clone());
            }
        }
        let common_count = analyses.len();
        if let Some(advanced) = self.advanced.get(base) {
            for row in advanced.analyses(classes, transitive) {
                let mut analysis = InflectionAnalysis {
                    label: display_rule_label(row.usage),
                    chain: vec![base.to_owned()],
                };
                if row.section != advanced::Section::Modern {
                    analysis.label.push_str(" · ");
                    analysis.label.push_str(row.section.name());
                }
                // The advanced inventory contains standard forms too. Keep the detailed
                // common-rule chain where both rules describe the same grammatical form.
                if row.section == advanced::Section::Modern
                    && row.pattern.is_none()
                    && analyses[..common_count].iter().any(|existing| {
                        existing
                            .label
                            .replace(" · ", " ")
                            .eq_ignore_ascii_case(row.usage)
                    })
                {
                    continue;
                }
                if let Some(attachment) = &row.attachment {
                    analysis.push(attachment);
                }
                if let Some(pattern) = &row.pattern {
                    analysis.append_pattern(pattern, surface);
                } else {
                    analysis.push(surface);
                }
                if !analyses.contains(&analysis) {
                    analyses.push(analysis);
                }
            }
        }
        InflectionAnalysis::deduplicate(&mut analyses);
        analyses
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PatternMatch {
    pub id: &'static str,
    pub form: PatternForm,
}

impl PatternMatch {
    fn name(&self) -> &str {
        match self.id {
            "te-shimau" => "Completion or regret",
            "te-iru" => "Ongoing action or state",
            "te-oku" => "Preparation",
            "nakereba-naranai" => "Obligation",
            "koto-ni-suru" => "Decision to do",
            "koto-ni-naru" => "Circumstantial decision",
            "ga-hayai-ka" => "As soon as",
            "no-da" => "Explanation",
            "kamoshirenai" => "Possibility",
            _ => "Grammar construction",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum PatternForm {
    Expanded(String),
    Construction { verb: String, ending: String },
}

pub struct ConjugatedForm {
    pub label: &'static str,
    pub variants: Vec<String>,
}

// These describe the matched rules, including the intermediate forms encoded
// by compound endings. The input is the ending from visit_rules, not a suffix
// inferred from the user's query.
fn rule_analysis(
    base: &str,
    class: Class,
    dictionary_ending: &str,
    stem: &str,
    ending: &str,
    label: &str,
    surface: &str,
) -> InflectionAnalysis {
    let prefix = base
        .strip_suffix(dictionary_ending)
        .expect("matched dictionary ending");
    let mut parts = vec![label];
    let mut analysis = InflectionAnalysis {
        label: String::new(),
        chain: vec![base.to_owned()],
    };
    if class == Class::SuruNoun {
        analysis.push(&format!("{base}する"));
    }
    if label_is_derived(label) {
        analysis.push(&format!("{prefix}{stem}る"));
        let inflection = POLITE
            .iter()
            .chain(NEGATIVE)
            .find_map(|&(rule_ending, label)| (rule_ending == ending).then_some(label))
            .or(match ending {
                "た" => Some("past"),
                "て" => Some("te-form"),
                "れば" => Some("conditional"),
                "よう" => Some("volitional"),
                "ましょう" => Some("polite volitional"),
                "ろ" | "よ" => Some("imperative"),
                "ざる" | "ぬ" => Some("literary negative"),
                "ず" => Some("negative continuative"),
                "" => Some("ます stem"),
                _ => None,
            });
        if let Some(inflection) = inflection {
            parts.push(inflection);
        }
    }
    let intermediate: &[&str] = match ending {
        "なかった" | "なくて" | "なければ" => &["ない"],
        "ました" | "ましょう" | "ません" => &["ます"],
        "ませんでした" => &["ます", "ません"],
        "くなかった" | "くなくて" | "くなければ" => &["くない"],
        "かったです" => &["かった"],
        "くないです" => &["くない"],
        "くなかったです" => &["くない", "くなかった"],
        "くありませんでした" => &["くありません"],
        "じゃなかった" | "じゃなくて" | "じゃなければ" | "じゃないです" => {
            &["じゃない"]
        }
        "ではなかった" | "ではなくて" | "ではなければ" | "ではないです" => {
            &["ではない"]
        }
        "じゃなかったです" => &["じゃない", "じゃなかった"],
        "ではなかったです" => &["ではない", "ではなかった"],
        "じゃありませんでした" => &["じゃありません"],
        "ではありませんでした" => &["ではありません"],
        _ => &[],
    };
    for intermediate in intermediate {
        analysis.push(&format!("{prefix}{stem}{intermediate}"));
    }
    analysis.label = parts
        .into_iter()
        .map(display_rule_label)
        .collect::<Vec<_>>()
        .join(" · ");
    analysis.push(surface);
    analysis
}

fn display_rule_label(label: &str) -> String {
    match label {
        "polite past" => "Polite · Past".into(),
        "polite negative" => "Polite · Negative".into(),
        "polite negative past" => "Polite · Negative · Past".into(),
        "negative past" => "Negative · Past".into(),
        "negative te-form" => "Negative · Te-form".into(),
        "negative conditional" => "Negative · Conditional".into(),
        "negative imperative" => "Negative · Imperative".into(),
        "polite volitional" => "Polite · Volitional".into(),
        "potential or passive" => "Potential or passive".into(),
        _ => {
            let mut label = label.to_owned();
            if let Some(first) = label.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            label
        }
    }
}

// Dictionary ending, polite stem, negative stem, past ending, te-form ending.
// The negative stem for aru is handled separately because it also drops the あ.
type Verb = (
    Class,
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
    &'static str,
);
const VERBS: &[Verb] = &[
    (Class::Ichidan, "る", "", Some(""), "た", "て"),
    (Class::Kureru, "る", "", Some(""), "た", "て"),
    (Class::GodanU, "う", "い", Some("わ"), "った", "って"),
    (Class::GodanKu, "く", "き", Some("か"), "いた", "いて"),
    (Class::GodanGu, "ぐ", "ぎ", Some("が"), "いだ", "いで"),
    (Class::GodanSu, "す", "し", Some("さ"), "した", "して"),
    (Class::GodanTsu, "つ", "ち", Some("た"), "った", "って"),
    (Class::GodanNu, "ぬ", "に", Some("な"), "んだ", "んで"),
    (Class::GodanBu, "ぶ", "び", Some("ば"), "んだ", "んで"),
    (Class::GodanMu, "む", "み", Some("ま"), "んだ", "んで"),
    (Class::GodanRu, "る", "り", Some("ら"), "った", "って"),
    (Class::Iku, "く", "き", Some("か"), "った", "って"),
    (Class::Aru, "る", "り", None, "った", "って"),
    (Class::Honorific, "る", "い", Some("ら"), "った", "って"),
    (Class::GodanUSpecial, "う", "い", Some("わ"), "うた", "うて"),
    (Class::Suru, "する", "し", Some("し"), "した", "して"),
    // Special する verbs admit both サ変 and godan-style negatives.
    (Class::SuruSpecial, "する", "し", Some("し"), "した", "して"),
    (Class::SuruSpecial, "する", "し", Some("さ"), "した", "して"),
    (Class::SuruNoun, "", "し", Some("し"), "した", "して"),
    (Class::Zuru, "ずる", "じ", Some("じ"), "じた", "じて"),
    (Class::Kuru, "くる", "き", Some("こ"), "きた", "きて"),
    (Class::Kuru, "来る", "来", Some("来"), "来た", "来て"),
    (Class::Kuru, "來る", "來", Some("來"), "來た", "來て"),
];

const POLITE: &[(&str, &str)] = &[
    ("ます", "polite"),
    ("ました", "polite past"),
    ("ません", "polite negative"),
    ("ませんでした", "polite negative past"),
];
const NEGATIVE: &[(&str, &str)] = &[
    ("ない", "negative"),
    ("なかった", "negative past"),
    ("なくて", "negative te-form"),
    ("なければ", "negative conditional"),
];

// Godan verbs use the e-row for potential, conditional, and imperative forms and the o-row for volitionals.
const GODAN_STEMS: &[(&str, &str, &str)] = &[
    ("う", "え", "お"),
    ("く", "け", "こ"),
    ("ぐ", "げ", "ご"),
    ("す", "せ", "そ"),
    ("つ", "て", "と"),
    ("ぬ", "ね", "の"),
    ("ぶ", "べ", "ぼ"),
    ("む", "め", "も"),
    ("る", "れ", "ろ"),
];

const CONTINUATIVE_STEM: &str = "continuative stem";

fn literary_negative_stem(class: Class, stem: &str) -> &str {
    match (class, stem) {
        (Class::Zuru, _) => "ぜ",
        (Class::Suru | Class::SuruSpecial | Class::SuruNoun, "し") => "せ",
        _ => stem,
    }
}

pub fn candidates(query: &str) -> Candidates {
    // Use identical punctuation handling for common and advanced rules.
    let query = query
        .trim_end_matches(['。', '、', ',', '!', '?', '！', '？'])
        .trim_end();
    let mut candidates = BaseCandidates::new();
    if query.is_empty() || query.len() > 4096 {
        return Candidates {
            by_base: candidates,
            advanced: Default::default(),
        };
    }
    constructions::add_candidates(query, &mut candidates);
    if let Some(expansion) = contractions::expand(query) {
        visit_rules(|class, dictionary_ending, stem, ending, label| {
            let fits = match expansion.attachment {
                "ない" => label == "negative" || (label_is_derived(label) && ending == "ない"),
                _ => label == "te-form" || (label_is_derived(label) && ending == "て"),
            };
            if fits
                && !matches!(class, Class::Adjective | Class::Good | Class::NaAdjective)
                && let Some(base) =
                    dictionary_form(&expansion.verb_form, class, dictionary_ending, stem, ending)
            {
                let mut analysis = rule_analysis(
                    &base,
                    class,
                    dictionary_ending,
                    stem,
                    ending,
                    label,
                    &expansion.verb_form,
                );
                analysis.label.push_str(" · ");
                analysis.label.push_str(expansion.pattern.name());
                if let Some(label) = expansion.auxiliary_label {
                    analysis.label.push_str(" · ");
                    analysis.label.push_str(&display_rule_label(label));
                }
                analysis.label.push_str(" · Casual contraction");
                analysis.append_pattern(&expansion.pattern, query);
                candidates.entry(base).or_default().push(Candidate {
                    classes: class.bit(),
                    analysis,
                });
            }
        });
    }
    visit_rules(|class, dictionary_ending, stem, ending, label| {
        if label == CONTINUATIVE_STEM {
            return;
        }
        if let Some(base) = dictionary_form(query, class, dictionary_ending, stem, ending)
            && base != query
        {
            let analysis =
                rule_analysis(&base, class, dictionary_ending, stem, ending, label, query);
            candidates.entry(base).or_default().push(Candidate {
                classes: class.bit(),
                analysis,
            });
        }
    });
    Candidates {
        by_base: candidates,
        advanced: advanced::find(query),
    }
}

fn dictionary_form(
    query: &str,
    class: Class,
    dictionary_ending: &str,
    stem: &str,
    ending: &str,
) -> Option<String> {
    let prefix = query.strip_suffix(ending)?.strip_suffix(stem)?;
    if prefix.is_empty() && matches!(class, Class::Ichidan | Class::Kureru | Class::SuruNoun) {
        return None;
    }
    if prefix.is_empty() && dictionary_ending.is_empty() {
        return None;
    }
    Some(format!("{prefix}{dictionary_ending}"))
}

pub(crate) fn label_is_derived(label: &str) -> bool {
    matches!(
        label,
        "potential" | "passive" | "potential or passive" | "causative" | "causative-passive"
    )
}

pub fn forms(spelling: &str, classes: u64) -> Vec<ConjugatedForm> {
    if classes == 0 {
        return Vec::new();
    }

    const ORDER: &[&str] = &[
        "dictionary form",
        "attributive",
        "plain nonpast",
        "polite",
        "past",
        "polite past",
        "negative",
        "polite negative",
        "negative past",
        "polite negative past",
        "te-form",
        "negative te-form",
        CONTINUATIVE_STEM,
        "conditional",
        "negative conditional",
        "adverbial",
        "change of state",
        "volitional",
        "polite volitional",
        "imperative",
        "negative imperative",
        "potential",
        "passive",
        "potential or passive",
        "causative",
        "causative-passive",
    ];

    let spelling: String = spelling.nfkc().collect();
    let katakana_spelling = spelling.ends_with(|ch| matches!(ch, 'ァ'..='ヶ'));
    let mut forms = HashMap::<&str, Vec<String>>::new();
    visit_rules(|class, dictionary_ending, stem, ending, label| {
        if classes & class.bit() == 0
            || (label_is_derived(label) && (ending != "る" || stem == "出来"))
        {
            return;
        }
        let katakana = katakana_spelling && !matches!(class, Class::SuruNoun | Class::NaAdjective);
        let suffix = if katakana {
            to_katakana(dictionary_ending)
        } else {
            dictionary_ending.to_owned()
        };
        let prefix = spelling.strip_suffix(&suffix).or_else(|| {
            (class == Class::Aru
                && dictionary_ending == "ある"
                && matches!(spelling.as_str(), "有る" | "在る"))
            .then_some("")
        });
        let Some(prefix) = prefix else { return };
        if prefix.is_empty() && matches!(class, Class::Ichidan | Class::Kureru | Class::SuruNoun) {
            return;
        }
        let dictionary_form = if class == Class::SuruNoun {
            format!("{spelling}する")
        } else {
            spelling.clone()
        };
        let dictionary_forms = forms.entry("dictionary form").or_default();
        if !dictionary_forms.contains(&dictionary_form) {
            dictionary_forms.push(dictionary_form);
        }
        let inflected = if katakana {
            format!("{prefix}{}{}", to_katakana(stem), to_katakana(ending))
        } else {
            format!("{prefix}{stem}{ending}")
        };
        let variants = forms.entry(label).or_default();
        if !variants.contains(&inflected) {
            variants.push(inflected);
        }
    });
    ORDER
        .iter()
        .filter_map(|&label| {
            forms
                .remove(label)
                .map(|variants| ConjugatedForm { label, variants })
        })
        .collect()
}

fn to_katakana(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            'ぁ'..='ゖ' | 'ゝ'..='ゞ' => char::from_u32(ch as u32 + 0x60).unwrap_or(ch),
            _ => ch,
        })
        .collect()
}

fn visit_rules(mut add: impl FnMut(Class, &'static str, &str, &str, &'static str)) {
    for &(class, dictionary_ending, polite_stem, negative_stem, past, te) in VERBS {
        for &(ending, label) in POLITE {
            add(class, dictionary_ending, polite_stem, ending, label);
        }
        if let Some(negative_stem) = negative_stem {
            for &(ending, label) in NEGATIVE {
                add(class, dictionary_ending, negative_stem, ending, label);
            }
        }
        add(class, dictionary_ending, "", past, "past");
        add(class, dictionary_ending, "", te, "te-form");
        let continuative_stem = if class == Class::Honorific {
            "り"
        } else {
            polite_stem
        };
        add(
            class,
            dictionary_ending,
            continuative_stem,
            "",
            CONTINUATIVE_STEM,
        );
        let prohibitive_base = if class == Class::SuruNoun {
            "する"
        } else {
            dictionary_ending
        };
        add(
            class,
            dictionary_ending,
            prohibitive_base,
            "な",
            "negative imperative",
        );
        add(
            class,
            dictionary_ending,
            polite_stem,
            "ましょう",
            "polite volitional",
        );

        match class {
            Class::Ichidan | Class::Kureru => {
                add(class, "る", "", "よう", "volitional");
                add(class, "る", "", "れば", "conditional");
                if class == Class::Kureru {
                    add(class, "る", "", "", "imperative");
                } else {
                    for ending in ["ろ", "よ"] {
                        add(class, "る", "", ending, "imperative");
                    }
                }
                add_derived_forms(&mut add, class, "る", "られ", "potential or passive");
                add_causative_forms(&mut add, class, "る", "させ");
            }
            Class::Suru | Class::SuruNoun | Class::SuruSpecial => {
                add(class, dictionary_ending, "", "すれば", "conditional");
                add(class, dictionary_ending, "", "しよう", "volitional");
                for ending in ["しろ", "せよ"] {
                    add(class, dictionary_ending, "", ending, "imperative");
                }
                add_derived_forms(&mut add, class, dictionary_ending, "され", "passive");
                add_causative_forms(&mut add, class, dictionary_ending, "させ");
                if class == Class::SuruSpecial {
                    add(class, dictionary_ending, "", "そう", "volitional");
                    add_derived_forms(&mut add, class, dictionary_ending, "せ", "potential");
                } else {
                    for stem in ["でき", "出来"] {
                        add_derived_forms(&mut add, class, dictionary_ending, stem, "potential");
                    }
                }
            }
            Class::Zuru => {
                add(class, dictionary_ending, "", "ずれば", "conditional");
                add(class, dictionary_ending, "", "じよう", "volitional");
                for ending in ["じろ", "ぜよ"] {
                    add(class, dictionary_ending, "", ending, "imperative");
                }
                add_derived_forms(
                    &mut add,
                    class,
                    dictionary_ending,
                    "ぜられ",
                    "potential or passive",
                );
                add_causative_forms(&mut add, class, dictionary_ending, "ぜさせ");
            }
            Class::Kuru => {
                let stem = negative_stem.expect("kuru has a negative stem");
                add(class, dictionary_ending, stem, "よう", "volitional");
                add(class, dictionary_ending, stem, "い", "imperative");
                let root = dictionary_ending.trim_end_matches('る');
                add(class, dictionary_ending, root, "れば", "conditional");
                add_derived_forms(
                    &mut add,
                    class,
                    dictionary_ending,
                    &format!("{stem}られ"),
                    "potential or passive",
                );
                add_causative_forms(&mut add, class, dictionary_ending, &format!("{stem}させ"));
            }
            _ => {
                let Some(&(_, e, o)) = GODAN_STEMS
                    .iter()
                    .find(|&&(ending, _, _)| ending == dictionary_ending)
                else {
                    continue;
                };
                add(class, dictionary_ending, e, "ば", "conditional");
                add(class, dictionary_ending, o, "う", "volitional");
                let imperative = if class == Class::Honorific {
                    polite_stem
                } else {
                    e
                };
                add(class, dictionary_ending, imperative, "", "imperative");
                if !matches!(class, Class::Aru | Class::Honorific)
                    && let Some(stem) = negative_stem
                {
                    add_derived_forms(&mut add, class, dictionary_ending, e, "potential");
                    add_derived_forms(
                        &mut add,
                        class,
                        dictionary_ending,
                        &format!("{stem}れ"),
                        "passive",
                    );
                    add_causative_forms(&mut add, class, dictionary_ending, &format!("{stem}せ"));
                    if class != Class::GodanSu {
                        add_derived_forms(
                            &mut add,
                            class,
                            dictionary_ending,
                            &format!("{stem}され"),
                            "causative-passive",
                        );
                    }
                }
            }
        }
    }
    for &(ending, label) in NEGATIVE {
        add(Class::Aru, "ある", "", ending, label);
    }

    for (class, dictionary_ending, stem) in
        [(Class::Adjective, "い", ""), (Class::Good, "いい", "よ")]
    {
        add(
            class,
            dictionary_ending,
            dictionary_ending,
            "",
            "attributive",
        );
        add(
            class,
            dictionary_ending,
            dictionary_ending,
            "です",
            "polite",
        );
        add(
            class,
            dictionary_ending,
            dictionary_ending,
            "なら",
            "conditional",
        );
        for (ending, label) in [
            ("かった", "past"),
            ("くない", "negative"),
            ("くなかった", "negative past"),
            ("くて", "te-form"),
            ("くなくて", "negative te-form"),
            ("ければ", "conditional"),
            ("かったら", "conditional"),
            ("くなければ", "negative conditional"),
            ("く", "adverbial"),
            ("くなる", "change of state"),
            ("かったです", "polite past"),
            ("くないです", "polite negative"),
            ("くなかったです", "polite negative past"),
            ("くありません", "polite negative"),
            ("くありませんでした", "polite negative past"),
        ] {
            add(class, dictionary_ending, stem, ending, label);
        }
    }
    for (ending, label) in [
        ("な", "attributive"),
        ("だ", "plain nonpast"),
        ("だった", "past"),
        ("です", "polite"),
        ("でした", "polite past"),
        ("じゃない", "negative"),
        ("ではない", "negative"),
        ("じゃなかった", "negative past"),
        ("ではなかった", "negative past"),
        ("じゃないです", "polite negative"),
        ("じゃありません", "polite negative"),
        ("ではないです", "polite negative"),
        ("ではありません", "polite negative"),
        ("じゃなかったです", "polite negative past"),
        ("じゃありませんでした", "polite negative past"),
        ("ではなかったです", "polite negative past"),
        ("ではありませんでした", "polite negative past"),
        ("で", "te-form"),
        ("じゃなくて", "negative te-form"),
        ("ではなくて", "negative te-form"),
        ("なら", "conditional"),
        ("だったら", "conditional"),
        ("であれば", "conditional"),
        ("じゃなければ", "negative conditional"),
        ("ではなければ", "negative conditional"),
        ("に", "adverbial"),
        ("になる", "change of state"),
    ] {
        add(Class::NaAdjective, "", "", ending, label);
    }
}

fn add_causative_forms(
    add: &mut impl FnMut(Class, &'static str, &str, &str, &'static str),
    class: Class,
    dictionary_ending: &'static str,
    stem: &str,
) {
    add_derived_forms(add, class, dictionary_ending, stem, "causative");
    add_derived_forms(
        add,
        class,
        dictionary_ending,
        &format!("{stem}られ"),
        "causative-passive",
    );
}

// Derived potential, passive, and causative stems use ichidan endings.
fn add_derived_forms(
    add: &mut impl FnMut(Class, &'static str, &str, &str, &'static str),
    class: Class,
    dictionary_ending: &'static str,
    stem: &str,
    label: &'static str,
) {
    let endings = [
        "る",
        "た",
        "て",
        "れば",
        "よう",
        "ましょう",
        "ざる",
        "ず",
        "ぬ",
    ]
    .into_iter()
    .chain(POLITE.iter().chain(NEGATIVE).map(|&(ending, _)| ending));
    for ending in endings {
        add(class, dictionary_ending, stem, ending, label);
    }
    if label == "causative" {
        for ending in ["ろ", "よ"] {
            add(class, dictionary_ending, stem, ending, label);
        }
    }
    if label != "potential" || matches!(stem, "でき" | "出来") {
        add(class, dictionary_ending, stem, "", label);
    }
}

/// Pair an inflected surface with the matching kana form across all rules,
/// including derived-stem endings omitted from conjugation charts.
pub fn inflect_reading(
    term: &str,
    reading: &str,
    classes: u64,
    reading_classes: u64,
    surface: &str,
) -> Option<String> {
    use crate::dictionary::normalize;
    if classes == 0 || reading_classes == 0 {
        return None;
    }
    let surface_norm = normalize(surface);
    let term_norm = normalize(term);
    let reading_norm = normalize(reading);
    fn strip_valid<'a>(base: &'a str, class: Class, dict_ending: &str) -> Option<&'a str> {
        let prefix = base.strip_suffix(dict_ending).or_else(|| {
            (class == Class::Aru && dict_ending == "ある" && matches!(base, "有る" | "在る"))
                .then_some("")
        })?;
        if prefix.is_empty() && matches!(class, Class::Ichidan | Class::Kureru | Class::SuruNoun) {
            return None;
        }
        Some(prefix)
    }
    let mut direct = None;
    visit_rules(|class, dict_ending, stem, ending, _| {
        if direct.is_some() || reading_classes & class.bit() == 0 {
            return;
        }
        if let Some(prefix) = strip_valid(&reading_norm, class, dict_ending)
            && format!("{prefix}{stem}{ending}") == surface_norm
        {
            direct = Some(format!("{prefix}{stem}{ending}"));
        }
    });
    if direct.is_some() {
        return direct;
    }
    let mut matched = None;
    visit_rules(|class, dict_ending, stem, ending, label| {
        if matched.is_some() || classes & class.bit() == 0 {
            return;
        }
        if let Some(prefix) = strip_valid(&term_norm, class, dict_ending)
            && format!("{prefix}{stem}{ending}") == surface_norm
        {
            matched = Some((class, stem.to_owned(), ending.to_owned(), label));
        }
    });
    let (class, stem, ending, label) = matched?;
    let mut out = None;
    visit_rules(|r_class, r_dict_ending, r_stem, r_ending, r_label| {
        if out.is_some()
            || r_class != class
            || r_label != label
            || r_ending != ending
            || (class != Class::Kuru && r_stem != stem)
            || reading_classes & r_class.bit() == 0
        {
            return;
        }
        if let Some(r_prefix) = strip_valid(&reading_norm, r_class, r_dict_ending) {
            out = Some(format!("{r_prefix}{r_stem}{r_ending}"));
        }
    });
    out
}

#[cfg(test)]
mod regression {
    use super::*;

    fn regular(surface: &str, base: &str, class: Class) -> bool {
        candidates(surface)
            .by_base
            .get(base)
            .is_some_and(|forms| forms.iter().any(|f| f.classes & class.bit() != 0))
    }

    #[test]
    fn common_charts_round_trip_across_classes() {
        use Class::*;
        let mut checked = 0;
        for (base, class) in [
            ("買う", GodanU),
            ("書く", GodanKu),
            ("泳ぐ", GodanGu),
            ("話す", GodanSu),
            ("待つ", GodanTsu),
            ("死ぬ", GodanNu),
            ("遊ぶ", GodanBu),
            ("読む", GodanMu),
            ("帰る", GodanRu),
            ("行く", Iku),
            ("ある", Aru),
            ("問う", GodanUSpecial),
            ("くださる", Honorific),
            ("見る", Ichidan),
            ("くれる", Kureru),
            ("来る", Kuru),
            ("くる", Kuru),
            ("する", Suru),
            ("愛する", SuruSpecial),
            ("勉強", SuruNoun),
            ("信ずる", Zuru),
            ("高い", Adjective),
            ("いい", Good),
            ("静か", NaAdjective),
        ] {
            for form in forms(base, class.bit()) {
                if matches!(form.label, CONTINUATIVE_STEM | "dictionary form") {
                    continue;
                }
                for spelling in form.variants {
                    if spelling == base {
                        continue;
                    }
                    assert!(
                        regular(&spelling, base, class),
                        "{base} → {spelling} ({})",
                        form.label
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 400, "only checked {checked} forms");
    }

    #[test]
    fn independent_expected_endings_and_rejected_regularizations() {
        use Class::*;
        for (base, class, valid, invalid) in [
            ("行く", Iku, "行った", "行いた"),
            ("買う", GodanU, "買わない", "買あない"),
            ("泳ぐ", GodanGu, "泳いで", "泳いて"),
            ("読む", GodanMu, "読んだ", "読った"),
            ("話す", GodanSu, "話した", "話った"),
            ("書く", GodanKu, "書かされた", "書させた"),
            ("食べる", Ichidan, "食べました。", "食べりました"),
            ("帰る", GodanRu, "帰らない", "帰ない"),
            ("くる", Kuru, "こない", "くない"),
            ("する", Suru, "しない", "すない"),
            ("勉強", SuruNoun, "勉強します", "勉強ます"),
            ("いい", Good, "よかった", "いかった"),
            ("ある", Aru, "ない", "あらない"),
            ("静か", NaAdjective, "静かでした", "静かかった"),
            ("問う", GodanUSpecial, "問うた", "問った"),
        ] {
            assert!(regular(valid, base, class), "{valid}");
            assert!(!regular(invalid, base, class), "{invalid}");
        }
        for query in [
            "",
            "。",
            "ました",
            "ませんでした",
            "た",
            "て",
            "ちゃった",
            "なかった",
        ] {
            let results = candidates(query);
            assert!(!results.lookup_terms().any(str::is_empty));
            assert!(!regular(query, "る", Ichidan));
        }
    }
}
