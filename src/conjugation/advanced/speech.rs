use super::{Example, Rule, add_rule};
use crate::conjugation::{Class, VERBS, label_is_derived, visit_rules};

pub(super) fn build(examples: &'static [Example], rules: &mut Vec<Rule>) {
    for (number, short, long, grammar) in [
        (405, "んです", "のです", "no-da"),
        (406, "んだ", "のだ", "no-da"),
        (407, "かもしんない", "かもしれない", "kamoshirenai"),
    ] {
        let example = &examples[number - 1];
        let mut attach = |class, dictionary, base: &str, show_in_chart| {
            let short_rule = add_rule(rules, example, class, dictionary, false, base, short);
            short_rule.show_in_chart = show_in_chart;
            short_rule.expansion = Some((grammar, format!("{base}{long}")));

            add_rule(rules, example, class, dictionary, false, base, long).show_in_chart = false;
            if number == 405 {
                let question = add_rule(rules, example, class, dictionary, false, base, "んですか");
                question.show_in_chart = false;
                question.expansion = Some((grammar, format!("{base}のですか")));
                add_rule(rules, example, class, dictionary, false, base, "のですか")
                    .show_in_chart = false;
            } else if number == 407 {
                let kanji = add_rule(
                    rules,
                    example,
                    class,
                    dictionary,
                    false,
                    base,
                    "かも知んない",
                );
                kanji.show_in_chart = false;
                kanji.expansion = Some((grammar, format!("{base}かも知れない")));
            }
        };

        // Show the nonpast forms in the chart and accept other plain forms in search.
        for &(class, dictionary, ..) in VERBS {
            let base = if class == Class::SuruNoun {
                "する"
            } else {
                dictionary
            };
            attach(class, dictionary, base, true);
        }
        visit_rules(|class, dictionary, stem, ending, label| {
            if label == "attributive" {
                let base = if class == Class::NaAdjective && number == 407 {
                    String::new()
                } else {
                    format!("{stem}{ending}")
                };
                attach(class, dictionary, &base, true);
            } else if matches!(label, "past" | "negative" | "negative past")
                || (label_is_derived(label) && matches!(ending, "る" | "た" | "ない" | "なかった"))
            {
                attach(class, dictionary, &format!("{stem}{ending}"), false);
            }
        });
    }

    for (dictionary, short) in [
        ("かも知れない", "かも知んない"),
        ("かもしれない", "かもしんない"),
    ] {
        let row = add_rule(
            rules,
            &examples[406],
            Class::Kamoshirenai,
            dictionary,
            true,
            "",
            short,
        );
        row.expansion = Some(("kamoshirenai", dictionary.to_owned()));
    }

    // The shift from ら to ん varies by word. List attested forms explicitly.
    for (dictionary, short, long) in [
        ("分かる", "分かんない", "分からない"),
        ("わかる", "わかんない", "わからない"),
        ("分る", "分んない", "分らない"),
        ("解る", "解んない", "解らない"),
        ("判る", "判んない", "判らない"),
        ("変わる", "変わんない", "変わらない"),
        ("かわる", "かわんない", "かわらない"),
    ] {
        let row = add_rule(
            rules,
            &examples[407],
            Class::GodanRu,
            dictionary,
            true,
            "",
            short,
        );
        row.expansion = Some(("", long.to_owned()));
    }
}
