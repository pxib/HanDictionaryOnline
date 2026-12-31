# Japanese morphology in Kotoba

Both the embedded model and the local research checkpoint now use the **KM02 architecture** (`assets/morph-model.bin`, 4.51 MB / 2,218,996 parameters; local `research-candidate.bin`, 5.41 MB / 2,633,208 parameters). `KM02` adds a 13-class script encoder with script-transition flags, multi-scale `Conv1d` (kernels 3 and 5), a 2-layer residual character BiLSTM, a word-span encoder, a residual word-level BiLSTM with a partial-label POS CRF, a POS-conditioned bottleneck lemma edit head (evaluated only at decoded word boundaries with applicable-suffix masking), and IEEE 754 `fp16` matrix storage. `src/morphology.rs` remains backward-compatible with `KM01` checkpoints for local overrides and comparison.

The **refined KM02 model with dictionary guidance** leads across written, spoken, Kansai dialect, and historical splits on this machine, eliminating the spoken-language forgetting seen with `KM01` refinement.

## Short-unit analysis

Each cell is segmentation F1 / joint F1 (%). Joint hits require the exact span, Universal POS tag and lemma. The Rust scorer concatenates each row's surfaces, includes punctuation and pools counts before computing F1. These existing splits have been evaluated before, so treat comparisons as descriptive.

| Split | Sentences | Bundled KM01 | Bundled KM02 | Mixed KM01 | Refined KM01 | Refined KM02 |
|---|---:|---:|---:|---:|---:|---:|
| GSD development | 507 | 96.60 / 92.74 | **97.50 / 94.46** | 96.06 / 90.01 | 96.79 / 93.07 | **97.69 / 94.49** |
| GSD test | 543 | 97.31 / 93.15 | **97.88 / 94.72** | 96.41 / 90.25 | 97.18 / 93.29 | **97.91 / 94.61** |
| PUD | 1,000 | 98.02 / 94.14 | **98.19 / 95.38** | 97.36 / 91.73 | 98.00 / 94.21 | **98.39 / 95.43** |
| Colloquial | 1,000 | 93.33 / 79.09 | **94.88 / 83.58** | 97.04 / 92.82 | 96.97 / 91.39 | **98.46 / 95.58** |
| Kansai dialect | 1,000 | 90.26 / 72.43 | **93.63 / 78.15** | 97.91 / 93.22 | 97.82 / 91.96 | **98.66 / 95.51** |
| Historical | 816 | 76.40 / 52.71 | **78.94 / 55.83** | 84.06 / 57.89 | 83.57 / 58.13 | **86.43 / 58.48** |

In a release build with a 4-row unrolled `accumulate` loop, `KM02` averaged 4.6–5.5 ms per written sentence (bundled) and 5.0–6.1 ms (refined); spoken and historical sentences averaged 1.6–3.4 ms. These figures include scoring and exclude dictionary search. On the 507 development sentences, Python and Rust produced zero mismatches for both `KM02` checkpoints with zero `fp16` quantization loss. The clean `KM02` bundled model (trained solely on GSD, KWDLC and Tatoeba/Tanaka with POS-projection masking on `の`/`や`/`か`/`私`/`および`/`あるいは`) outperforms the previous 100k-sentence `KM01` refined checkpoint on GSD dev, GSD test and PUD.

## Dictionary links

Kotoba still requires a dictionary candidate for every clickable link. A link that cuts through a predicted unit pays six extra cost points. A matching lemma can save up to three points, with a floor to keep particles from becoming free. A verified inflection can cover several units. Numeric units, units following numerals, and ungrammatical `ADP + ず (AUX)` pairs (e.g., mis-split `のみ + ず` in `川のみずを飲む。`) are exempt so the dictionary can resolve them directly. An earlier rule that rewarded every particle equally broke readings or spacing in three regression tests.

The table counts **cuts / exact lemma matches**. Fewer cuts and more matches are better. A cut is a distinct link edge inside a reference unit. An exact match requires one link to span one whole reference unit and its headword or reading to match the lemma. These diagnostics miss valid longer links such as 食べました and do not measure the correctness of readings or meanings.

| Sample | Rules alone | Rules + bundled KM02 | Rules + refined KM02 |
|---|---:|---:|---:|
| GSD development, all 507 | 260 / 5,581 | 225 / 5,668 | 224 / 5,670 |
| GSD test, first 100 | 41 / 792 | 30 / 804 | 29 / 805 |
| PUD, first 100 | 14 / 1,377 | 7 / 1,398 | 7 / 1,398 |
| Colloquial, first 100 | 23 / 467 | 17 / 476 | 19 / 476 |
| Kansai dialect, first 100 | 18 / 302 | 18 / 303 | 15 / 306 |
| Historical, first 100 | 225 / 954 | 224 / 963 | 223 / 966 |

Across the 500 test examples the refined `KM02` hybrid reduced cuts from 321 to 293 and increased exact matches from 3,892 to 3,951 (12,486 linked characters vs. 12,466 rules alone). The bundled `KM02` hybrid reduced cuts from 321 to 296 and increased exact matches from 3,892 to 3,944 (12,482 linked characters). The samples are consecutive and were checked while developing the rule. They do not establish performance on unseen text.

## Contextual readings

The short-unit scores above measure raw checkpoints. Kotoba resolves the ambiguous verb stem 行っ before matching full conjugations. It looks for the preceding argument, including activity nouns marked by も or は. The chosen lemma guides the dictionary link, furigana and romaji. For 一日 the date or duration changes the pronunciation while the short-unit lemmas can stay identical.

Across the local development and test files, only 57 annotated 行っ tokens have lemma 行く (48) or 行う (9). The old を heuristic got 55 right given gold boundaries. The raw bundled and refined `KM02` models got **54/57** (up from 31/57 in `KM01`) and **57/57** (up from 54/57 in `KM01`), respectively. With the context rules both got **56/57** right, counting boundary errors as misses. The single remaining resolved miss is a distant object in PUD. These results include development examples used during implementation; the small, uneven sample cannot establish a general accuracy gain.

The local JSONL files omit kana. Separate regression tests check the actual readings, including both uses of 一日 in a single sentence, and compare the vocabulary and morphology views for 行った. Run `cargo test --release --locked sentence_links` for those checks.

## Reading model

Kotoba trains one small multinomial logistic regression per ambiguous spelling. The 161 headwords and the shared stem 行っ have 8,831 training instances in total. The trainer found 17,413 eligible annotations in GSD training and added [158 original examples](tools/reading-examples.tsv). It retained groups with two or more readings and six or more observations. Inputs include neighboring characters, script types and nearby kanji up to eight characters away. Punctuation and repeated targets limit how far a cue can travel.

The model ranks attested readings after dictionary segmentation. A score gap of 1.1 logits allows the leading reading to replace a dictionary default. Explicit context hints, including calendar dates, take priority. Inflected options must pass deconjugation. The separate 行っ classifier learns from the preceding context of 行く and 行う, including particles within twelve characters. It can support an activity reading across an intervening phrase ending in で when an object is present and support reaches 80%. The 57-token result above was unchanged.

### Reading checks

With **complete sentence input**, the first 100 GSD test sentences and first 100 PUD sentences had 210 eligible targets covered by the ranker. Exactly 100 aligned to a whole dictionary link. The previous readings matched 79 of those 100 kana labels and the new readings matched 88. Fourteen changed to the reference reading and five changed away. Counting every unaligned target as a miss gives 79/210 and 88/210. This conservative measure also penalizes valid compound and inflection groupings.

With **reference boundaries supplied**, each target is looked up directly in its sentence. This isolates kana selection from tokenization. Counts exclude changed inflectional surfaces, alternate spellings without a matching dictionary label, and the separate 行っ task. The kana are UniDic annotations, which may differ from a speaker's preference.

| Split | Eligible targets | Covered by model | Previous matches | New matches |
|---|---:|---:|---:|---:|
| GSD dev | 1,271 | 617 | 365 | 555 |
| GSD test | 1,185 | 571 | 375 | 513 |
| PUD test | 2,672 | 1,303 | 858 | 1,202 |

On the two test splits with supplied boundaries, selected readings with model support below 75% matched 150/248 labels, those with 75–89% matched 313/337 and those with 90% or more matched 1,222/1,226. Scores are softmax shares among the learned labels. Treat them as a cue for review. Unscored choices include explicit rules and dictionary defaults. A high score does not guarantee a correct reading or segmentation.

The [30 original challenge sentences](tools/reading-challenge.tsv) check surface kana including inflections with the refined checkpoint. Of 24 targets aligned to whole links, 21 matched before ranking and 23 after. Six lacked a matching span. The model retained the food reading of 辛い in one emotional context. These small tests were inspected during development.

### Reproduce the reading checks

Place the original UD Japanese r2.16 CoNLL-U files in `target/morph-training/` as `ja_gsd-ud-train.conllu`, `ja_gsd-ud-dev.conllu`, `ja_gsd-ud-test.conllu` and `ja_pud-ud-test.conllu`. Use the project's `assets/reference.bin`. The first command regenerates the bundled weights using only the training file and supplemental examples. The next build embeds those weights.

```powershell
cargo test --release --locked train_reading_model -- --ignored --nocapture
cargo test --release --locked -- --ignored --nocapture benchmark_readings benchmark_linked_readings benchmark_surface_readings
```

For the refined configuration, use the copied test executable described below with the benchmark filters and `--ignored --nocapture`.

## Running locally

Kotoba embeds the [bundled KM02 model](assets/SOURCES.md#japanese-morphology). A compatible `KM01` or `KM02` file named `morph-model.bin` beside the running executable overrides it at startup. Remove that file and restart to use the embedded model. Keep local research files out of releases. The mixed and refined checkpoints include additional research corpora with different use terms, including Nagoya and Kansai conversation data.

The optional benchmarks need the original local `morphology-data/` directory. The link benchmark also needs `assets/reference.bin`. Run from the repository root.

```powershell
cargo test --release --locked morphology::evaluation::compare_checkpoints -- --ignored --nocapture
cargo test --release --locked morphology::evaluation::compare_links -- --ignored --nocapture
cargo test --release --locked morphology::evaluation::compare_iku_okonau -- --ignored --nocapture
```

To repeat the refined link run, copy the test executable printed by `cargo test --release --locked --no-run` into a fresh directory under `target`, put a copy of `morphology-data/research-candidate.bin` beside it as `morph-model.bin`, and invoke the copied executable from the project root with `compare_links --ignored --nocapture`. The checkpoint comparison loads `baseline.bin` (`KM01`), the embedded `KM02` bundled model, `research-mixed.bin` (`KM01`), optional `research-candidate-km01.bin` (`KM01`), and `research-candidate.bin` (`KM02`). It averages `mixed` and `refined` in memory only when both are `KM01` checkpoints with identical vocabularies.
