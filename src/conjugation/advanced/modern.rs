use super::{Example, Rule, add_rule, extensions};
use crate::conjugation::{Class, literary_negative_stem, visit_rules};

use crate::conjugation::Verb;

pub(super) fn build(examples: &'static [Example], rules: &mut Vec<Rule>, verb: Verb) {
    let (class, dictionary_ending, polite, negative, past, te) = verb;
    let suru = matches!(class, Class::Suru | Class::SuruSpecial | Class::SuruNoun);
    let dictionary = if class == Class::SuruNoun {
        "する"
    } else {
        dictionary_ending
    };
    let stem = if class == Class::Honorific {
        "り"
    } else {
        polite
    };
    let irrealis = negative.unwrap_or("ら");
    let literary_negative = literary_negative_stem(class, irrealis);
    let mut common = Vec::new();
    visit_rules(|rule_class, ending, base, suffix, label| {
        if rule_class == class
            && ending == dictionary_ending
            && !base.contains("出来")
            && (suffix == "る" || matches!(label, "imperative" | "conditional" | "volitional"))
        {
            common.push((label, format!("{base}{suffix}")));
        }
    });
    let main_form = |name| {
        common
            .iter()
            .find(|(label, _)| *label == name)
            .map(|(_, form)| form.as_str())
    };
    let potential = main_form("potential").or_else(|| main_form("potential or passive"));
    let passive = main_form("passive").or_else(|| main_form("potential or passive"));
    let causative = main_form("causative");
    let nasal_te = te.ends_with('で');
    let te_stem = te.strip_suffix(['て', 'で']).expect("te-form ending");
    let kansai_te = if class == Class::GodanU { "うて" } else { te };
    let kansai_te_stem = kansai_te.strip_suffix(['て', 'で']).unwrap();
    for example in examples {
        let n = example.number;
        let mut emit = |base, tail| {
            add_rule(rules, example, class, dictionary_ending, false, base, tail);
        };
        let mut attach = |base, model| {
            emit(
                base,
                example
                    .spelling
                    .strip_prefix(model)
                    .expect("example attachment"),
            )
        };
        match n {
            1..=11 | 13..=15 | 99..=118 => attach(dictionary, "行く"),
            12 => {
                attach(dictionary, "行く");
                if matches!(class, Class::Ichidan | Class::Kureru) {
                    attach(stem, "行く");
                }
            }
            125 => {
                attach(stem, "行き");
                emit(stem, "える");
            }
            16..=19 | 21..=30 | 38..=39 | 119..=138 => attach(stem, "行き"),
            20 => emit(
                stem,
                if matches!(class, Class::Ichidan | Class::Kureru | Class::Kuru) {
                    "やしない"
                } else {
                    "ゃしない"
                },
            ),
            31..=37 => attach(polite, "行き"),
            40..=52 | 144..=155 => {
                let tail = example.spelling.strip_prefix("行か").unwrap();
                if let Some(negative) = negative {
                    emit(negative, tail);
                } else {
                    for spelling in ["ある", "有る", "在る"] {
                        add_rule(rules, example, class, spelling, true, "", tail);
                    }
                }
            }
            53..=54 => {
                let headwords: &[&str] = match (class, dictionary_ending) {
                    (Class::Iku, "く") => &["行く", "往く", "いく", "ゆく"],
                    (Class::Kuru, ending) => &[ending],
                    _ => &[],
                };
                for &headword in headwords {
                    add_rule(rules, example, class, headword, true, "", example.spelling);
                }
            }
            55..=58 | 139..=143 => attach(literary_negative, "行か"),
            59 | 60 | 62..=65 | 67..=68 => {
                let forms = match n {
                    59 => [passive, None],
                    60 => [causative, None],
                    62 => [main_form("causative-passive"), None],
                    63 => [
                        common
                            .iter()
                            .find(|(label, form)| {
                                *label == "causative-passive" && form.ends_with("される")
                            })
                            .map(|(_, form)| form.as_str()),
                        None,
                    ],
                    64 => [
                        main_form("imperative"),
                        common
                            .iter()
                            .filter(|(label, _)| *label == "imperative")
                            .nth(1)
                            .map(|(_, form)| form.as_str()),
                    ],
                    65 => [main_form("conditional"), None],
                    67 => [potential, None],
                    68 => [main_form("volitional"), None],
                    _ => unreachable!(),
                };
                for form in forms.into_iter().flatten() {
                    if n != 63
                        || !matches!(class, Class::Suru | Class::SuruNoun | Class::SuruSpecial)
                    {
                        emit(form, "");
                    }
                }
            }
            61 => {
                if let Some(base) = causative.and_then(|form| form.strip_suffix("せる")) {
                    emit(base, "す");
                }
            }
            66 => {
                if let Some(base) = main_form("conditional") {
                    attach(base, "行けば");
                }
            }
            69..=76 | 79..=92 | 156..=166 | 169..=172 | 175..=180 => attach(te, "行って"),
            77 => emit(te_stem, if nasal_te { "じゃう" } else { "ちゃう" }),
            78 => emit(te_stem, if nasal_te { "じまう" } else { "ちまう" }),
            93..=98 => attach(past, "行った"),
            167 => emit(te_stem, if nasal_te { "どく" } else { "とく" }),
            168 => emit(te_stem, if nasal_te { "どいた" } else { "といた" }),
            173..=174 => attach(te, "行って"),
            181..=188 => {
                if let Some(base) = main_form("volitional") {
                    attach(base, "行こう");
                }
            }
            189..=190 => {
                let tail = if n == 189 { "" } else { "かった" };
                let variants: &[&str] = if suru {
                    &["せえへん", "しへん", "しいひん"]
                } else if class == Class::Kuru {
                    match dictionary_ending {
                        "くる" => &["けえへん", "きへん", "きいひん", "こおへん"],
                        "来る" => &["来えへん", "来へん", "来いひん", "来おへん"],
                        _ => &["來えへん", "來へん", "來いひん", "來おへん"],
                    }
                } else {
                    &[]
                };
                for variant in variants {
                    emit(variant, tail);
                }
                if variants.is_empty() {
                    emit(irrealis, example.spelling.strip_prefix("行か").unwrap());
                }
                if n == 190 {
                    emit(literary_negative, "んかった");
                }
            }
            191 => {
                if let Some(base) = potential.and_then(|form| form.strip_suffix('る')) {
                    emit(base, "へん");
                    if let Some(short) = base.strip_suffix("られ") {
                        emit(short, "れへん");
                    }
                }
            }
            192..=193 => {
                attach(literary_negative, "行か");
                if n == 192 && suru && literary_negative != stem {
                    attach(stem, "行か");
                }
            }
            194 => attach(
                if class == Class::GodanU {
                    "うた"
                } else {
                    past
                },
                "行った",
            ),
            195 => attach(kansai_te, "行って"),
            196 => emit(kansai_te_stem, if nasal_te { "どる" } else { "とる" }),
            197 => {
                attach(stem, "行き");
                if !suru
                    && !matches!(class, Class::Kuru | Class::Ichidan | Class::Kureru)
                    && irrealis != stem
                {
                    attach(irrealis, "行き");
                }
            }
            198 => attach(stem, "行き"),
            _ => {}
        }
    }
    extensions::build(examples, rules, verb, potential, causative);
}
