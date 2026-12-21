use super::{Example, Rule, Section, add_rule};
use crate::conjugation::Class::{self, *};
use crate::conjugation::groups::Group::{
    self, Attributive, Continuative, Irrealis, Realis, Terminal,
};

pub fn class_from_tag(tag: &str, spelling: &str) -> Option<Class> {
    Some(match tag {
        "v5r" if matches!(spelling, "蹴る" | "ける") => ClassicalLowerIchidan,
        "v5r-i" | "vr" => ClassicalRau,
        "v5n" | "vn" => ClassicalNau,
        "vs-i" | "vs-s" | "vs-c" => ClassicalSuru,
        "vk" => ClassicalKuru,
        "v1" if matches!(
            spelling,
            "見る"
                | "観る"
                | "視る"
                | "診る"
                | "看る"
                | "みる"
                | "着る"
                | "きる"
                | "射る"
                | "鋳る"
                | "居る"
                | "ゐる"
                | "似る"
                | "にる"
                | "煮る"
                | "干る"
                | "ひる"
                | "率る"
        ) =>
        {
            ClassicalUpperIchidan
        }
        "v1" if matches!(
            spelling,
            "起きる" | "おきる" | "過ぎる" | "すぎる" | "落ちる" | "おちる"
        ) =>
        {
            ClassicalUpperNidan
        }
        "v1" if matches!(
            spelling,
            "食べる" | "たべる" | "受ける" | "うける" | "告げる" | "つげる" | "寝る" | "ねる"
        ) =>
        {
            ClassicalLowerNidan
        }
        "v2a-s" | "v5uru" => ClassicalEru,
        "v2w-s" => ClassicalWauNidan,
        tag if tag.starts_with("v4") || tag.starts_with("v5") => ClassicalYodan,
        tag if tag.starts_with("v2") && tag.ends_with("-k") => ClassicalUpperNidan,
        tag if tag.starts_with("v2") && tag.ends_with("-s") => ClassicalLowerNidan,
        _ => return None,
    })
}

struct Bases<'a> {
    irrealis: &'a str,
    stem: &'a str,
    terminal: Option<&'a str>,
    realis: Option<&'a str>,
    completive: Option<&'a str>,
    short_auxiliaries: bool,
}

pub(super) fn build(examples: &'static [Example], rules: &mut Vec<Rule>) {
    let examples = &examples[198..];
    for (ending, a, i, u, e) in [
        ("う", "は", "ひ", "ふ", "へ"),
        ("ふ", "は", "ひ", "ふ", "へ"),
        ("く", "か", "き", "く", "け"),
        ("ぐ", "が", "ぎ", "ぐ", "げ"),
        ("す", "さ", "し", "す", "せ"),
        ("つ", "た", "ち", "つ", "て"),
        ("ぬ", "な", "に", "ぬ", "ね"),
        ("ぶ", "ば", "び", "ぶ", "べ"),
        ("む", "ま", "み", "む", "め"),
        ("る", "ら", "り", "る", "れ"),
    ] {
        emit(
            examples,
            rules,
            ClassicalYodan,
            ending,
            Bases {
                irrealis: a,
                stem: i,
                terminal: Some(u),
                realis: Some(e),
                completive: Some(e),
                short_auxiliaries: true,
            },
        );
    }
    for (u, i, e) in [
        ("う", "い", "え"),
        ("く", "き", "け"),
        ("ぐ", "ぎ", "げ"),
        ("す", "し", "せ"),
        ("ず", "じ", "ぜ"),
        ("つ", "ち", "て"),
        ("づ", "ぢ", "で"),
        ("ぬ", "に", "ね"),
        ("ふ", "ひ", "へ"),
        ("ぶ", "び", "べ"),
        ("む", "み", "め"),
        ("ゆ", "い", "え"),
        ("る", "り", "れ"),
    ] {
        for (class, stem) in [(ClassicalUpperNidan, i), (ClassicalLowerNidan, e)] {
            let realis = format!("{u}れ");
            emit(
                examples,
                rules,
                class,
                u,
                Bases {
                    irrealis: stem,
                    stem,
                    terminal: Some(u),
                    realis: Some(&realis),
                    completive: None,
                    short_auxiliaries: false,
                },
            );
        }
    }
    for (class, dictionary, stem, terminal, realis) in [
        (ClassicalUpperNidan, "きる", "き", "く", "くれ"),
        (ClassicalUpperNidan, "ぎる", "ぎ", "ぐ", "ぐれ"),
        (ClassicalUpperNidan, "ちる", "ち", "つ", "つれ"),
        (ClassicalLowerNidan, "ける", "け", "く", "くれ"),
        (ClassicalLowerNidan, "げる", "げ", "ぐ", "ぐれ"),
        (ClassicalLowerNidan, "べる", "べ", "ぶ", "ぶれ"),
        (ClassicalLowerNidan, "ねる", "ね", "ぬ", "ぬれ"),
        (ClassicalLowerNidan, "寝る", "寝", "寝", "寝れ"),
        (ClassicalEru, "う", "え", "う", "うれ"),
        (ClassicalEru, "得", "得", "得", "得れ"),
        (ClassicalEru, "得る", "得", "得", "得れ"),
        (ClassicalWauNidan, "う", "ゑ", "う", "うれ"),
        (ClassicalUpperIchidan, "る", "", "る", "れ"),
        (ClassicalLowerIchidan, "る", "", "る", "れ"),
    ] {
        emit(
            examples,
            rules,
            class,
            dictionary,
            Bases {
                irrealis: stem,
                stem,
                terminal: Some(terminal),
                realis: Some(realis),
                completive: None,
                short_auxiliaries: false,
            },
        );
    }
    for (class, dictionary, irrealis, stem, terminal, realis, completive, short_auxiliaries) in [
        (ClassicalKuru, "くる", "こ", "き", "く", "くれ", None, false),
        (ClassicalKuru, "く", "こ", "き", "く", "くれ", None, false),
        (ClassicalKuru, "来る", "来", "来", "来", "来れ", None, false),
        (ClassicalKuru, "来", "来", "来", "来", "来れ", None, false),
        (ClassicalKuru, "來る", "來", "來", "來", "來れ", None, false),
        (ClassicalKuru, "來", "來", "來", "來", "來れ", None, false),
        (
            ClassicalSuru,
            "する",
            "せ",
            "し",
            "す",
            "すれ",
            Some("せ"),
            false,
        ),
        (
            ClassicalSuru,
            "す",
            "せ",
            "し",
            "す",
            "すれ",
            Some("せ"),
            false,
        ),
        (SuruNoun, "", "せ", "し", "す", "すれ", Some("せ"), false),
        (Zuru, "ずる", "ぜ", "じ", "ず", "ずれ", Some("ぜ"), false),
        (Zuru, "ず", "ぜ", "じ", "ず", "ずれ", Some("ぜ"), false),
        (ClassicalNau, "ぬ", "な", "に", "ぬ", "ぬれ", None, true),
        // Terminal-attaching auxiliaries take the attributive of ラ変 verbs.
        (ClassicalRau, "り", "ら", "り", "る", "れ", None, true),
        (ClassicalRau, "る", "ら", "り", "る", "れ", None, true),
    ] {
        emit(
            examples,
            rules,
            class,
            dictionary,
            Bases {
                irrealis,
                stem,
                terminal: Some(terminal),
                realis: Some(realis),
                completive,
                short_auxiliaries,
            },
        );
    }
    // The two attachment stems are shared with modern ichidan. The historical
    // terminal and realis need either a historical tag or a known counterpart.
    for class in [Ichidan, Kureru] {
        emit(
            examples,
            rules,
            class,
            "る",
            Bases {
                irrealis: "",
                stem: "",
                terminal: None,
                realis: None,
                completive: None,
                short_auxiliaries: false,
            },
        );
    }
}

fn emit(
    examples: &'static [Example],
    rules: &mut Vec<Rule>,
    class: Class,
    dictionary: &'static str,
    bases: Bases<'_>,
) {
    for example in examples
        .iter()
        .filter(|example| example.section == Section::Classical)
    {
        let n = example.number;
        let mut add = |base, tail, group: Group| {
            add_rule(rules, example, class, dictionary, false, base, tail).groups |= group.bit();
        };
        let (base, model, group) = match n {
            199 => {
                add(
                    bases.irrealis,
                    if bases.short_auxiliaries {
                        "る"
                    } else {
                        "らる"
                    },
                    Irrealis,
                );
                continue;
            }
            200 => {
                add(
                    bases.irrealis,
                    if bases.short_auxiliaries {
                        "す"
                    } else {
                        "さす"
                    },
                    Irrealis,
                );
                continue;
            }
            201..=212 | 266..=270 | 280..=281 | 284..=285 | 351..=356 | 373..=375 => {
                (Some(bases.irrealis), "行か", Irrealis)
            }
            214..=215 | 357 if matches!(class, ClassicalKuru | ClassicalSuru | SuruNoun | Zuru) => {
                (Some(bases.irrealis), "行き", Irrealis)
            }
            213..=219 | 221..=234 | 256..=263 | 271..=279 | 357..=362 | 371..=372 => {
                (Some(bases.stem), "行き", Continuative)
            }
            235..=248 | 282..=283 | 363..=365 => (
                bases.terminal,
                "行く",
                if class == ClassicalRau {
                    Attributive
                } else {
                    Terminal
                },
            ),
            249..=252 => (
                bases.completive,
                "行け",
                if matches!(class, ClassicalSuru | SuruNoun | Zuru) {
                    Irrealis
                } else {
                    Realis
                },
            ),
            253..=255 => (bases.realis, "行け", Realis),
            264..=265 => {
                let tail = example.spelling.strip_prefix("行か").unwrap();
                if bases.short_auxiliaries {
                    add(bases.irrealis, tail, Irrealis);
                } else {
                    add(bases.irrealis, &format!("さ{tail}"), Irrealis);
                }
                continue;
            }
            366..=370 => {
                let tail = example.spelling.strip_prefix("行か").unwrap();
                let long_prefix = if n <= 368 { "ら" } else { "さ" };
                if bases.short_auxiliaries {
                    add(bases.irrealis, tail, Irrealis);
                } else {
                    add(bases.irrealis, &format!("{long_prefix}{tail}"), Irrealis);
                }
                continue;
            }
            // The inventory's stacked completive 行きてつ is not a productive attachment.
            220 => continue,
            _ => unreachable!(),
        };
        if let Some(base) = base {
            add(
                base,
                example
                    .spelling
                    .strip_prefix(model)
                    .expect("classical attachment"),
                group,
            );
        }
    }
}
