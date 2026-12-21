use super::{Example, Rule, add_rule};
use crate::conjugation::Verb;
use crate::conjugation::{Class, GODAN_STEMS, literary_negative_stem};

struct Builder<'a> {
    rules: &'a mut Vec<Rule>,
    example: &'static Example,
    class: Class,
    dictionary_ending: &'static str,
}

impl Builder<'_> {
    fn suffix(&mut self, base: &str, tail: &str) -> &mut Rule {
        add_rule(
            self.rules,
            self.example,
            self.class,
            self.dictionary_ending,
            false,
            base,
            tail,
        )
    }

    fn exact(&mut self, dictionary: &'static str, suffix: &str) -> &mut Rule {
        add_rule(
            self.rules,
            self.example,
            self.class,
            dictionary,
            true,
            "",
            suffix,
        )
    }

    fn negative(&mut self, stem: Option<&str>, tail: &str) {
        if let Some(stem) = stem {
            self.suffix(stem, tail);
        } else {
            for base in ["ある", "有る", "在る"] {
                self.exact(base, tail);
            }
        }
    }

    fn contraction(&mut self, base: &str, short: &str, expanded: String, grammar: &'static str) {
        self.suffix(base, short).expansion = Some((grammar, expanded));
    }
}

pub(super) fn build(
    examples: &'static [Example],
    rules: &mut Vec<Rule>,
    verb: Verb,
    potential: Option<&str>,
    causative: Option<&str>,
) {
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
    let godan = GODAN_STEMS
        .iter()
        .any(|&(ending, _, _)| ending == dictionary_ending)
        && !matches!(class, Class::Ichidan | Class::Kureru);
    let voiced = te.ends_with('で');
    let te_stem = te.strip_suffix(['て', 'で']).unwrap();
    let completion = if voiced { "じゃ" } else { "ちゃ" };
    let preparation = if voiced { "ど" } else { "と" };
    for example in &examples[285..] {
        let n = example.number;
        let mut row = Builder {
            rules,
            example,
            class,
            dictionary_ending,
        };
        match n {
            286..=290 => {
                let (short, long) = [
                    ("りゃ", "いれば"),
                    ("なきゃ", "いなければ"),
                    ("なくちゃ", "いなくては"),
                    ("んの", "いるの"),
                    ("んだ", "いるんだ"),
                ][n - 286];
                row.contraction(te, short, format!("{te}{long}"), "te-iru");
            }
            291..=293 => {
                let (short, long) = [
                    ("った", "しまった"),
                    ("えば", "しまえば"),
                    ("いな", "しまいなさい"),
                ][n - 291];
                row.contraction(
                    te_stem,
                    &format!("{completion}{short}"),
                    format!("{te}{long}"),
                    "te-shimau",
                );
            }
            294 => {
                for end in ["ダメ", "駄目"] {
                    row.contraction(
                        te_stem,
                        &format!("{completion}{end}"),
                        format!("{te}はだめ"),
                        "te-wa-ikenai",
                    );
                }
            }
            295..=297 => {
                let (short, long) =
                    [("けば", "おけば"), ("きゃ", "おけば"), ("いて", "おいて")][n - 295];
                row.contraction(
                    te_stem,
                    &format!("{preparation}{short}"),
                    format!("{te}{long}"),
                    "te-oku",
                );
            }
            298..=300 => {
                let (short, long) = [
                    ("にゃ", "なければ"),
                    ("なくっちゃ", "なくては"),
                    ("なきゃなんない", "なければならない"),
                ][n - 298];
                if let Some(base) = negative {
                    row.contraction(base, short, format!("{base}{long}"), "nakereba-naranai");
                } else {
                    for base in ["ある", "有る", "在る"] {
                        row.exact(base, short).expansion =
                            Some(("nakereba-naranai", long.to_owned()));
                    }
                }
            }
            301..=302 => {
                let (short, long) = [("たかない", "たくはない"), ("たきゃ", "たければ")][n - 301];
                row.contraction(stem, short, format!("{stem}{long}"), "tai");
            }
            303 => row.contraction(
                dictionary,
                "んじゃねえ",
                format!("{dictionary}のではない"),
                "",
            ),
            304 if matches!(class, Class::Ichidan | Class::Kureru | Class::Kuru) => {
                if let (Some(base), Some(potential)) = (negative, potential) {
                    row.contraction(base, "れる", potential.to_owned(), "");
                }
            }
            305 if godan => {
                if let Some(base) = potential.and_then(|word| word.strip_suffix('る')) {
                    row.contraction(base, "れる", format!("{base}る"), "");
                }
            }
            306 if godan => {
                if let (Some(base), Some(causative)) = (negative, causative) {
                    row.contraction(base, "させる", causative.to_owned(), "");
                }
            }
            307..=316 => {
                let open_ending = example.spelling.strip_prefix("お読み").unwrap();
                if suru {
                    let rule = row.suffix("", open_ending);
                    rule.prefix = "ご";
                    rule.alternate_prefix = Some("御");
                    rule.minimum_root_chars = 2;
                } else if class != Class::Kuru {
                    let rule = row.suffix(stem, open_ending);
                    rule.prefix = "お";
                    rule.alternate_prefix = Some("御");
                    rule.minimum_root_chars = 2usize.saturating_sub(stem.chars().count());
                }
            }
            317 => {
                if let Some(base) = causative.and_then(|form| form.strip_suffix('る')) {
                    row.suffix(base, "て頂く");
                }
            }
            318 => {
                row.suffix(te, "差し上げる");
            }
            319 => {
                row.suffix(stem, "申す");
            }
            320 => {
                row.suffix(stem, "給う");
            }
            321..=334 | 336 => {
                row.suffix(dictionary, example.spelling.strip_prefix("行く").unwrap());
            }
            335 => {
                if let Some(base) = negative {
                    row.suffix(base, "ないか").repeated = Some(format!("{dictionary}か"));
                } else {
                    for (base, form) in [
                        ("ある", "あるかないか"),
                        ("有る", "有るかないか"),
                        ("在る", "在るかないか"),
                    ] {
                        row.exact(base, form);
                    }
                }
            }
            337..=345 => {
                row.suffix(past, example.spelling.strip_prefix("行った").unwrap());
            }
            346 if class == Class::GodanRu => {
                for (base, form) in [
                    ("気になる", "気になってならない"),
                    ("きになる", "きになってならない"),
                ] {
                    row.exact(base, form);
                }
            }
            346 if class == Class::Ichidan => {
                for (base, form) in [
                    ("思える", "思えてならない"),
                    ("おもえる", "おもえてならない"),
                    ("感じる", "感じてならない"),
                    ("かんじる", "かんじてならない"),
                ] {
                    row.exact(base, form);
                }
            }
            347..=348 => row.negative(negative, example.spelling.strip_prefix("行か").unwrap()),
            349..=350 | 402..=403 => {
                if let Some(potential) = potential {
                    match n {
                        350 => {
                            row.suffix(potential, "ものなら");
                        }
                        402 => {
                            row.suffix(potential, "ようになった");
                        }
                        403 => {
                            row.suffix(potential.strip_suffix('る').unwrap(), "なかった");
                        }
                        _ => {
                            row.suffix(potential.strip_suffix('る').unwrap(), "ないことはない");
                        }
                    }
                }
            }
            376..=380 | 388 | 391 => {
                row.suffix(
                    literary_negative,
                    example.spelling.strip_prefix("行か").unwrap(),
                );
            }
            381 => {
                row.suffix(stem, "よる");
            }
            382 => {
                row.suffix(te_stem, if voiced { "どる" } else { "とる" });
            }
            383 => {
                row.suffix(te_stem, if voiced { "じょる" } else { "ちょる" });
            }
            384 => {
                row.suffix(te_stem, &format!("{completion}った"));
            }
            385 => {
                row.suffix(dictionary, "べ");
            }
            386 if class == Class::Iku => {
                for (dict, variant) in [("行く", "行ぐ"), ("いく", "いぐ")] {
                    row.exact(dict, variant);
                }
            }
            387 => row.negative(negative, "ねえ"),
            389 => {
                row.suffix(stem, "んさい");
            }
            390 if godan => {
                row.suffix(stem, "ゃあ");
            }
            392..=393 => row.negative(
                negative,
                if n == 392 {
                    "ないです"
                } else {
                    "なかったです"
                },
            ),
            394..=395 | 401 => {
                row.suffix(
                    dictionary,
                    match n {
                        394 => "と",
                        395 => "なら",
                        _ => "ようになった",
                    },
                );
            }
            396 => {
                for tail in ["ないと", "ないといけない"] {
                    row.negative(negative, tail);
                }
            }
            397 => {
                row.suffix(polite, "ませんか");
            }
            398 => row.negative(negative, "ないでください"),
            399 => {
                if let Some(base) = causative.and_then(|form| form.strip_suffix('る')) {
                    row.suffix(base, "てください");
                }
            }
            400 => {
                row.suffix(past, "ことがある");
            }
            404 => {
                if let Some(base) = causative.and_then(|form| form.strip_suffix('る')) {
                    row.suffix(base, "なかった");
                }
            }
            _ => {}
        }
    }
}
