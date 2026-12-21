use super::{CONTINUATIVE_STEM, Class, PatternForm, PatternMatch, label_is_derived, visit_rules};
use std::{cmp::Reverse, sync::OnceLock};

pub(super) struct Expansion {
    pub attachment: &'static str,
    pub verb_form: String,
    pub pattern: PatternMatch,
    pub auxiliary_label: Option<&'static str>,
}

struct Rule {
    short: String,
    long: String,
    attachment: &'static str,
    grammar_id: &'static str,
    auxiliary_label: Option<&'static str>,
}

pub(super) fn expand(query: &str) -> Option<Expansion> {
    rules().iter().find_map(|rule| {
        let prefix = query
            .strip_suffix(&rule.short)
            .filter(|prefix| !prefix.is_empty())?;
        Some(Expansion {
            attachment: rule.attachment,
            verb_form: format!("{prefix}{}", rule.attachment),
            auxiliary_label: rule.auxiliary_label,
            pattern: PatternMatch {
                id: rule.grammar_id,
                form: PatternForm::Expanded(format!("{prefix}{}", rule.long)),
            },
        })
    })
}

fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let mut rules = Vec::new();
        // The short auxiliary takes the same endings as the expanded one.
        for (short, full_stem, attachment, class, base_ending, grammar_id) in [
            ("ちゃ", "しま", "て", Class::GodanU, "う", "te-shimau"),
            ("じゃ", "しま", "で", Class::GodanU, "う", "te-shimau"),
            ("ちま", "しま", "て", Class::GodanU, "う", "te-shimau"),
            ("じま", "しま", "で", Class::GodanU, "う", "te-shimau"),
            ("て", "い", "て", Class::Ichidan, "る", "te-iru"),
            ("で", "い", "で", Class::Ichidan, "る", "te-iru"),
            ("と", "お", "て", Class::GodanKu, "く", "te-oku"),
            ("ど", "お", "で", Class::GodanKu, "く", "te-oku"),
        ] {
            let mut add = |stem: &str, ending: &str, auxiliary_label| {
                rules.push(Rule {
                    short: format!("{short}{stem}{ending}"),
                    long: format!("{attachment}{full_stem}{stem}{ending}"),
                    attachment,
                    grammar_id,
                    auxiliary_label,
                });
            };
            add("", base_ending, None);
            visit_rules(|rule_class, _, stem, ending, label| {
                if rule_class == class && !label_is_derived(label) && label != CONTINUATIVE_STEM {
                    add(stem, ending, Some(label));
                }
            });
        }
        for (short, long) in [("なきゃ", "なければ"), ("なくちゃ", "なくては")] {
            for tail in [
                "",
                "いけない",
                "いけません",
                "ならない",
                "なりません",
                "だめ",
            ] {
                rules.push(Rule {
                    short: format!("{short}{tail}"),
                    long: format!("{long}{tail}"),
                    attachment: "ない",
                    grammar_id: "nakereba-naranai",
                    auxiliary_label: None,
                });
            }
        }
        rules.sort_by_key(|rule| Reverse(rule.short.len()));
        rules
    })
}
