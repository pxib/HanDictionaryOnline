//! Local benchmarks. No corpus or research checkpoint is needed by cargo test.
use super::*;
use std::{fs, time::Instant};

#[derive(Deserialize)]
struct Row {
    tokens: Vec<(String, String, String)>,
}

fn rows(split: &str) -> Vec<Row> {
    fs::read_to_string(format!("morphology-data/{split}.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

impl Row {
    fn text(&self) -> String {
        self.tokens.iter().map(|t| t.0.as_str()).collect()
    }
}

// Isolate the ambiguous stem, counting missing or misaligned predictions
// as errors. The corpora label lemmas, so this cannot score kana directly.
#[test]
#[ignore = "needs local morphology-data splits"]
fn compare_iku_okonau() {
    for split in ["dev", "gsd", "pud", "colloquial", "dialectal", "historical"] {
        let mut counts = [[0; 4]; 2];
        for row in rows(split) {
            let text = row.text();
            if !text.contains("行っ") {
                continue;
            }
            let raw = MODEL.analyze(&text);
            let resolved = analyze(&text);
            let mut offset = 0;
            for (form, _, lemma) in &row.tokens {
                let start = offset;
                offset += form.len();
                if form != "行っ" || !matches!(lemma.as_str(), "行く" | "行う") {
                    continue;
                }
                let stats = &mut counts[usize::from(lemma == "行う")];
                let prefix = &text[..start];
                let i = prefix.chars().count();
                let mut end = 0;
                stats[0] += 1;
                stats[1] += usize::from(prefix.ends_with('を') == (lemma == "行う"));
                stats[2] += usize::from(raw.iter().any(|(surface, _, base)| {
                    end += surface.len();
                    end == offset && surface == form && base == lemma
                }));
                stats[3] += usize::from(
                    resolved
                        .iter()
                        .any(|t| t.range == (i..i + 2) && &t.lemma == lemma),
                );
            }
        }
        println!("{split} 行く/行う [total, を rule, model, resolved] {counts:?}");
    }
}

// A learner link can cover multiple short units. Measure exact matches too,
// but count a cut only where a link edge falls inside a reference unit.
#[test]
#[ignore = "needs local morphology-data and reference.bin"]
fn compare_links() {
    assert!(crate::reference::available());
    for split in ["dev", "gsd", "pud", "colloquial", "dialectal", "historical"] {
        let data = rows(split);
        let mut totals = [[0usize; 5]; 2];
        let mut count = 0;
        for row in data.iter().take(if split == "dev" { 507 } else { 100 }) {
            let sentence = row.text();
            let tokens = analyze(&sentence);
            let mut gold = vec![None; sentence.chars().count() + 1];
            let mut cursor = 0;
            for (form, _, lemma) in &row.tokens {
                let end = cursor + form.chars().count();
                gold[cursor] = Some((end, lemma));
                cursor = end;
            }
            count += row.tokens.len();
            for (stats, hints) in totals.iter_mut().zip([&[][..], &tokens[..]]) {
                let links = crate::reference::sentence_words(&sentence, hints);
                let mut cuts = std::collections::HashSet::new();
                for (range, word) in links {
                    stats[0] += 1;
                    stats[1] += range.len();
                    for edge in [range.start, range.end] {
                        if edge != cursor && gold[edge].is_none() {
                            cuts.insert(edge);
                        }
                    }
                    if let Some((end, lemma)) = gold[range.start]
                        && end == range.end
                    {
                        stats[3] += 1;
                        stats[4] += usize::from(word.term == *lemma || word.reading == *lemma);
                    }
                }
                stats[2] += cuts.len();
            }
        }
        println!(
            "{split} gold={count} [links, chars, cuts, exact, exact+lemma] rules/hybrid {totals:?}"
        );
    }
}

#[test]
#[ignore = "needs local morphology-data checkpoints and splits"]
fn compare_checkpoints() {
    let load = |name| {
        Model::load(&fs::read(format!("morphology-data/{name}.bin")).unwrap()).unwrap()
    };
    let mixed = load("research-mixed");
    let refined = load("research-candidate");
    let baseline = load("baseline");
    let bundled = Model::load(BUNDLED).unwrap();
    let mut models: Vec<(&str, &Model)> = vec![
        ("baseline", &baseline),
        ("bundled", &bundled),
        ("mixed", &mixed),
        ("refined", &refined),
    ];
    let refined_km01 = std::path::Path::new("morphology-data/research-candidate-km01.bin")
        .exists()
        .then(|| load("research-candidate-km01"));
    if let Some(m) = refined_km01.as_ref() {
        models.push(("refined_km01", m));
    }
    let blend = match (&mixed, &refined) {
        (Model::V1(m), Model::V1(r)) if m.vocab == r.vocab => {
            let weights = r
                .weights
                .iter()
                .zip(&m.weights)
                .map(|(w, mw)| (*w + mw) * 0.5)
                .collect();
            Some(Model::V1(ModelV1 {
                vocab: Vocab {
                    chars: r.vocab.chars.clone(),
                    tags: r.vocab.tags.clone(),
                    edits: r.vocab.edits.clone(),
                },
                weights,
            }))
        }
        _ => None,
    };
    if let Some(b) = blend.as_ref() {
        models.push(("blend", b));
    }
    for split in ["dev", "gsd", "pud", "colloquial", "dialectal", "historical"] {
        let data = rows(split);
        for &(name, model) in &models {
            let mut hits = [0usize; 4];
            let mut total = 0;
            let start = Instant::now();
            for row in &data {
                let text = row.text();
                let predicted = model.analyze(&text);
                total += predicted.len() + row.tokens.len();
                let mut ends = row
                    .tokens
                    .iter()
                    .scan(0, |pos, (form, tag, lemma)| {
                        *pos += form.len();
                        Some((*pos, form, tag, lemma))
                    })
                    .peekable();
                let mut end = 0;
                for (form, pos, lemma) in predicted {
                    end += form.len();
                    while ends.next_if(|t| t.0 < end).is_some() {}
                    if let Some((_, gold, tag, base)) = ends.next_if(|t| t.0 == end)
                        && form == gold
                    {
                        hits[0] += 1;
                        hits[1] += usize::from(pos == tag);
                        hits[2] += usize::from(lemma == *base);
                        hits[3] += usize::from(pos == tag && lemma == *base);
                    }
                }
            }
            let f1 = hits.map(|n| 200. * n as f64 / total as f64);
            println!(
                "{split} {name} {f1:.3?} {:.3} ms",
                start.elapsed().as_secs_f64() * 1000. / data.len() as f64
            );
        }
    }
}

#[test]
#[ignore = "needs target/morph-training/dev-python.tsv and MORPH_PARITY_MODEL"]
fn verify_km02_parity() {
    let model_path =
        std::env::var("MORPH_PARITY_MODEL").unwrap_or_else(|_| "target/morph-training/km02-gsd.bin".into());
    let tsv_path =
        std::env::var("MORPH_PARITY_TSV").unwrap_or_else(|_| "target/morph-training/dev-python.tsv".into());
    let model = Model::load(&fs::read(&model_path).unwrap()).unwrap();
    let data = rows("dev");
    let expected_lines: Vec<String> = fs::read_to_string(&tsv_path)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(data.len(), expected_lines.len());
    let mut mismatches = 0;
    let start = Instant::now();
    for (idx, (row, exp)) in data.iter().zip(&expected_lines).enumerate() {
        let text = row.text();
        let pred = model.analyze(&text);
        let got = pred
            .iter()
            .map(|(f, p, l)| format!("{f}\x1f{p}\x1f{l}"))
            .collect::<Vec<_>>()
            .join("\t");
        if got != *exp {
            if mismatches < 5 {
                println!("MISMATCH row {idx}: {text}\n  py: {exp}\n  rs: {got}");
            }
            mismatches += 1;
        }
    }
    let ms = start.elapsed().as_secs_f64() * 1000. / data.len() as f64;
    println!("parity model={model_path} sentences={} mismatches={mismatches} mean={ms:.3} ms", data.len());
    assert_eq!(mismatches, 0);
}
