use super::{
    BaseCandidates, CONTINUATIVE_STEM, Candidate, Class, InflectionAnalysis, PatternForm,
    PatternMatch, VERBS, dictionary_form, label_is_derived, rule_analysis, visit_rules,
};
use std::sync::OnceLock;

#[derive(Clone, Copy)]
enum Attachment {
    Nonpast,
    Affirmative,
}

impl Attachment {
    fn accepts(self, label: &str, ending: &str) -> bool {
        if label_is_derived(label) && ending == "る" {
            return true;
        }
        let (form, derived_ending) = match self {
            Self::Nonpast => ("negative", "ない"),
            Self::Affirmative => ("past", "た"),
        };
        label == form || (label_is_derived(label) && ending == derived_ending)
    }
}

struct Match<'a> {
    verb: &'a str,
    ending: &'a str,
    grammar_id: &'static str,
    attachment: Attachment,
}

pub(super) fn add_candidates(query: &str, candidates: &mut BaseCandidates) {
    let Some(found) = find(query) else { return };
    let pattern = PatternMatch {
        id: found.grammar_id,
        form: PatternForm::Construction {
            verb: found.verb.to_owned(),
            ending: found.ending.to_owned(),
        },
    };
    let mut add = |base, classes, mut analysis: InflectionAnalysis| {
        if !analysis.label.is_empty() {
            analysis.label.push_str(" · ");
        }
        analysis.label.push_str(pattern.name());
        analysis.append_pattern(&pattern, query);
        candidates
            .entry(base)
            .or_default()
            .push(Candidate { classes, analysis });
    };
    let verb_classes = VERBS
        .iter()
        .fold(0, |mask, &(class, ..)| mask | class.bit());
    add(
        found.verb.to_owned(),
        verb_classes & !Class::SuruNoun.bit(),
        InflectionAnalysis {
            label: String::new(),
            chain: vec![found.verb.to_owned()],
        },
    );
    if let Some(noun) = found
        .verb
        .strip_suffix("する")
        .filter(|noun| !noun.is_empty())
    {
        add(
            noun.to_owned(),
            Class::SuruNoun.bit(),
            InflectionAnalysis {
                label: String::new(),
                chain: vec![noun.to_owned()],
            },
        );
    }
    visit_rules(|class, dictionary_ending, stem, ending, label| {
        if !matches!(class, Class::Adjective | Class::Good | Class::NaAdjective)
            && found.attachment.accepts(label, ending)
            && let Some(base) = dictionary_form(found.verb, class, dictionary_ending, stem, ending)
        {
            let analysis = rule_analysis(
                &base,
                class,
                dictionary_ending,
                stem,
                ending,
                label,
                found.verb,
            );
            add(base, class.bit(), analysis);
        }
    });
}

fn find(query: &str) -> Option<Match<'_>> {
    let query = query
        .trim_end_matches(['。', '、', ',', '!', '?'])
        .trim_end();
    for marker in ["ことに", "事に"] {
        if let Some((verb, tail)) = query.rsplit_once(marker)
            && !verb.is_empty()
            && let Some((_, grammar_id)) =
                decision_tails().iter().find(|(ending, _)| ending == tail)
        {
            return Some(Match {
                verb,
                ending: &query[verb.len()..],
                grammar_id,
                attachment: Attachment::Nonpast,
            });
        }
    }
    for ending in ["が早いか", "がはやいか"] {
        if let Some(verb) = query.strip_suffix(ending).filter(|verb| !verb.is_empty()) {
            return Some(Match {
                verb,
                ending,
                grammar_id: "ga-hayai-ka",
                attachment: Attachment::Affirmative,
            });
        }
    }
    None
}

fn decision_tails() -> &'static [(String, &'static str)] {
    static TAILS: OnceLock<Vec<(String, &'static str)>> = OnceLock::new();
    TAILS.get_or_init(|| {
        let mut tails = Vec::new();
        for (class, root, base, grammar_id) in [
            (Class::Suru, "", "する", "koto-ni-suru"),
            (Class::GodanRu, "な", "なる", "koto-ni-naru"),
        ] {
            tails.push((base.to_owned(), grammar_id));
            visit_rules(|rule_class, _, stem, ending, label| {
                if rule_class != class || label_is_derived(label) || label == CONTINUATIVE_STEM {
                    return;
                }
                let tail = format!("{root}{stem}{ending}");
                if label == "te-form" {
                    for auxiliary in [
                        "いる",
                        "いた",
                        "います",
                        "いました",
                        "いない",
                        "いなかった",
                        "いません",
                        "いませんでした",
                    ] {
                        tails.push((format!("{tail}{auxiliary}"), grammar_id));
                    }
                }
                tails.push((tail, grammar_id));
            });
        }
        tails
    })
}
