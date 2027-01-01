//! Offline trainer and reading benchmarks. See morphology-evaluation.md.
use super::*;
use std::fs;

struct Example {
    sentence: usize,
    term: String,
    reading: String,
    left: String,
    right: String,
    exact: bool,
}

fn corpus(split: &str) -> Vec<Example> {
    let file = fs::read_to_string(format!("target/morph-training/ja_{split}.conllu"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut examples = vec![];
    let mut dictionary = HashMap::new();
    for (sentence, block) in file.split("\n\n").enumerate() {
        let rows: Vec<_> = block
            .lines()
            .filter(|s| !s.starts_with('#'))
            .map(|s| s.split('\t').collect::<Vec<_>>())
            .filter(|t| t.len() == 10)
            .collect();
        let text: String = rows.iter().map(|row| row[1]).collect();
        let mut end = 0;
        for row in rows {
            let start = end;
            end += row[1].len();
            if !row[1].chars().any(|c| c.is_kanji()) {
                continue;
            }
            let Some(info) = row[9]
                .split('|')
                .find_map(|s| s.strip_prefix("UnidicInfo="))
            else {
                continue;
            };
            let fields: Vec<_> = info.split(',').collect();
            // Use orthographic base + kana base. The phonetic field may
            // lengthen a vowel (セー instead of せい), or include inflection.
            if fields.len() != 10 || fields[2] != row[1] {
                continue;
            }
            let term = fields[3];
            if term != row[1] && !matches!(row[3], "VERB" | "ADJ") {
                continue;
            }
            // Project all inflections of the two verbs onto their shared
            // stem. Only the preceding context is available to this model.
            if row[3] == "VERB"
                && matches!(term, "行う" | "行く")
                && matches!(fields[7], "オコナウ" | "イク")
            {
                examples.push(Example {
                    sentence,
                    term: "行っ".into(),
                    reading: fields[7].to_hiragana(),
                    left: text[..start].into(),
                    right: String::new(),
                    exact: false,
                });
                continue;
            }
            let readings = dictionary
                .entry(term.to_owned())
                .or_insert_with(|| readings_for(term).collect::<std::collections::HashSet<_>>());
            if readings.len() < 2 {
                continue;
            }
            let reading = fields[7].to_hiragana();
            if readings.contains(&reading) {
                examples.push(Example {
                    sentence,
                    term: term.to_owned(),
                    reading,
                    exact: term == row[1],
                    left: text[..start].into(),
                    right: text[end..].into(),
                });
            }
        }
    }
    examples
}

fn fit(rows: &[Example]) -> Option<Classifier> {
    let mut labels: Vec<_> = rows.iter().map(|r| r.reading.clone()).collect();
    labels.sort();
    labels.dedup();
    if rows.len() < 6 || labels.len() < 2 {
        return None;
    }
    let samples: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                features(&r.term, &r.term, &r.left, &r.right),
                labels.binary_search(&r.reading).unwrap(),
            )
        })
        .collect();
    let mut weights = BTreeMap::<String, Vec<f64>>::new();
    // Deterministic full-batch gradient ascent with an L2 penalty.
    for _ in 0..60 {
        let mut grad = BTreeMap::<&str, Vec<f64>>::new();
        for (keys, gold) in &samples {
            let mut logits = vec![0_f64; labels.len()];
            for w in keys.iter().filter_map(|k| weights.get(k)) {
                for (s, a) in logits.iter_mut().zip(w) {
                    *s += a;
                }
            }
            let norm: f64 = logits
                .iter_mut()
                .map(|s| {
                    *s = s.exp();
                    *s
                })
                .sum();
            for key in keys {
                let g = grad.entry(key).or_insert_with(|| vec![0.; labels.len()]);
                for (i, v) in g.iter_mut().enumerate() {
                    *v += f64::from(i == *gold) - logits[i] / norm;
                }
            }
        }
        for (key, g) in grad {
            let w = weights
                .entry(key.into())
                .or_insert_with(|| vec![0.; labels.len()]);
            for (v, d) in w.iter_mut().zip(g) {
                *v += 0.45 * (d - 0.65 * *v) / rows.len() as f64;
            }
        }
    }
    let weights = weights
        .into_iter()
        .map(|(k, w)| {
            (
                k,
                w.iter()
                    .map(|x| (x * 1000.).round() as i16)
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, w)| w.iter().any(|v| v.abs() >= 10))
        .collect();
    Some(Classifier { labels, weights })
}

#[test]
#[ignore = "regenerate assets/reading-model.json.gz with local GSD train and reference.bin"]
fn train_reading_model() {
    use std::io::Write;
    assert!(available());
    let mut rows = corpus("gsd-ud-train");
    assert!(rows.len() > 10000);
    let n = rows.len();
    for line in include_str!("../../../../tools/reading-examples.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let mut fields = line.split('\t');
        let term = fields.next().unwrap();
        let reading = fields.next().unwrap();
        assert!(readings_for(term).any(|r| r == reading), "{term} {reading}");
        for text in fields {
            let (left, right) = text.split_once(term).unwrap();
            rows.push(Example {
                sentence: 0,
                term: term.into(),
                reading: reading.into(),
                left: left.into(),
                right: right.into(),
                exact: true,
            });
        }
    }
    println!("{n} GSD and {} supplemental labels", rows.len() - n);
    let mut groups = BTreeMap::new();
    for row in rows {
        groups
            .entry(row.term.clone())
            .or_insert_with(Vec::new)
            .push(row);
    }
    let models: Models = groups
        .iter()
        .filter_map(|(term, rows)| fit(rows).map(|m| (term.clone(), m)))
        .collect();
    println!(
        "{} headwords, {} training instances",
        models.len(),
        models.keys().map(|key| groups[key].len()).sum::<usize>()
    );
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gz.write_all(&serde_json::to_vec(&models).unwrap()).unwrap();
    fs::write("assets/reading-model.json.gz", gz.finish().unwrap()).unwrap();
}

#[test]
#[ignore = "full sentence lookup on local UD test files"]
fn benchmark_linked_readings() {
    assert!(available());
    for split in ["gsd-ud-test", "pud-ud-test"] {
        let mut previous = None;
        let mut links = vec![];
        let mut total = 0;
        let mut aligned = 0;
        let mut old = 0;
        let mut new = 0;
        let mut losses = 0;
        for row in corpus(split)
            .into_iter()
            .filter(|r| r.sentence < 100 && r.exact && MODELS.contains_key(&r.term))
        {
            total += 1;
            if previous != Some(row.sentence) {
                let text = format!("{}{}{}", row.left, row.term, row.right);
                links = sentence_words(&text, &crate::morphology::analyze(&text));
                previous = Some(row.sentence);
            }
            let start = row.left.chars().count();
            let range = start..start + row.term.chars().count();
            if let Some((_, link)) = links.iter().find(|(r, _)| *r == range) {
                aligned += 1;
                let mut word = link.clone();
                rank(&mut word, &row.term, &row.left, &row.right);
                old += usize::from(link.reading == row.reading);
                new += usize::from(word.reading == row.reading);
                losses += usize::from(link.reading == row.reading && word.reading != row.reading);
            }
        }
        assert!(aligned > 0);
        println!("{split} {aligned}/{total} aligned, old {old}, new {new}, losses {losses}");
    }
}

#[test]
#[ignore = "requires local UD dev/test files and reference.bin"]
fn benchmark_readings() {
    assert!(available());
    for split in ["gsd-ud-dev", "gsd-ud-test", "pud-ud-test"] {
        let mut total = 0;
        let mut covered = 0;
        let mut baseline = 0;
        let mut ranked = 0;
        let mut gains = 0;
        let mut losses = 0;
        let mut bands = [[0; 2]; 3];
        for row in corpus(split).into_iter().filter(|r| r.exact) {
            total += 1;
            if !MODELS.contains_key(&row.term) {
                continue;
            }
            let text = format!("{}{}{}", row.left, row.term, row.right);
            let Some(mut word) = sentence_exact(&row.term, &text, &row.left, &row.right) else {
                continue;
            };
            covered += 1;
            let old = word.reading == row.reading;
            let advice = rank(&mut word, &row.term, &row.left, &row.right);
            let new = word.reading == row.reading;
            baseline += usize::from(old);
            ranked += usize::from(new);
            gains += usize::from(!old && new);
            losses += usize::from(old && !new);
            if let Some(s) = advice.and_then(|a| a.support) {
                let band = &mut bands[if s >= 90 {
                    2
                } else if s >= 75 {
                    1
                } else {
                    0
                }];
                band[0] += usize::from(new);
                band[1] += 1;
            }
        }
        assert!(covered > 0);
        println!(
            "{split} covered {covered}/{total}, old {baseline}, new {ranked}, +{gains} -{losses}, bands {bands:?}"
        );
    }
}
