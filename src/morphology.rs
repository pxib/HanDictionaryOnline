//! Japanese short-unit segmentation, Universal POS tags and lemmas.
use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock};

const H: usize = 128;
const GATES: usize = 4 * H;

#[derive(Deserialize, PartialEq)]
struct Vocab {
    chars: HashMap<char, usize>,
    tags: Vec<String>,
    edits: Vec<(String, String)>,
}

enum Model {
    V1(ModelV1),
    V2(Box<ModelV2>),
}

struct ModelV1 {
    vocab: Vocab,
    weights: Vec<f32>,
}

#[derive(Deserialize)]
struct ConfigV2 {
    char_dim: usize,
    script_dim: usize,
    num_scripts: usize,
    conv3_dim: usize,
    conv5_dim: usize,
    char_hidden: usize,
    word_dim: usize,
    word_hidden: usize,
    lemma_dim: usize,
}

#[derive(Deserialize)]
struct HeaderV2 {
    chars: HashMap<char, usize>,
    tags: Vec<String>,
    edits: Vec<(String, String)>,
    config: ConfigV2,
}

struct LstmLayer {
    input_size: usize,
    hidden_size: usize,
    weight_ih: Vec<f32>,
    weight_hh: Vec<f32>,
    bias: Vec<f32>,
}

struct LayerNorm {
    weight: Vec<f32>,
    bias: Vec<f32>,
}

struct Linear {
    weight: Vec<f32>,
    bias: Vec<f32>,
}

struct ModelV2 {
    chars: HashMap<char, usize>,
    tags: Vec<String>,
    edits: Vec<(String, String)>,
    cfg: ConfigV2,
    in_dim: usize,
    char_out: usize,
    seg_transitions: [f32; 16],
    pos_start: Vec<f32>,
    pos_end: Vec<f32>,
    pos_trans: Vec<f32>,
    char_emb: Vec<f32>,
    script_emb: Vec<f32>,
    conv3: Conv1d,
    conv5: Conv1d,
    ln_conv: LayerNorm,
    char_lstm: [LstmLayer; 4],
    ln_char: LayerNorm,
    seg_head: Linear,
    span_proj: Linear,
    ln_span: LayerNorm,
    word_lstm: [LstmLayer; 2],
    ln_word: LayerNorm,
    pos_head: Linear,
    lemma_fc1: Linear,
    lemma_fc2: Linear,
}

const BUNDLED: &[u8] = include_bytes!("../assets/morph-model.bin");

// Only load an optional local checkpoint alongside the executable. A broken
// or incompatible file must not disable sentence search.
static MODEL: LazyLock<Model> = LazyLock::new(|| {
    std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("morph-model.bin"))
        .filter(|path| {
            path.metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 16 * 1024 * 1024)
        })
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| Model::load(&bytes).ok())
        .unwrap_or_else(|| Model::load(BUNDLED).expect("bundled morphology model"))
});

#[derive(Debug)]
pub struct Token {
    pub range: std::ops::Range<usize>,
    pub pos: &'static str,
    pub lemma: String,
}

// Both 行く and 行う inflect to 行っ. Look only at the argument just
// before this verb, allowing an intervening adverb but no clause boundary.
// A topic or focus particle can replace を, as in 研究も行った.
fn iku_or_okonau(previous: &[(&str, &str, String)]) -> &'static str {
    let argument = match previous {
        [rest @ .., (_, "ADV", _)] => rest,
        [rest @ .., (_, _, _), ("的", _, _), ("に", _, _)] => rest,
        [
            rest @ ..,
            ("実際" | "定期的" | "同時" | "慎重" | "事前", _, _),
            ("に", _, _),
        ] => rest,
        _ => previous,
    };
    match argument {
        [
            ..,
            ("道" | "街道" | "路" | "道のり" | "ルート", _, _),
            ("を", _, _),
        ] => "行く",
        [.., ("を", _, _)] => "行う",
        [.., (noun, pos, _), ("も" | "は", _, _)] => match *noun {
            // Common activities also work without the optional index.
            "研究" | "調査" | "実験" | "検査" | "試験" | "作業" | "活動" | "業務" | "投票"
            | "議論" => "行う",
            // A transitive する noun (e.g. 点検) is evidence for an activity.
            // Intransitive する nouns also include trips and other motion.
            _ if *pos == "NOUN"
                && crate::reference::local_matches(noun).iter().any(|w| {
                    w.term == *noun
                        && w.common
                        && w.transitive()
                        && w.pos.iter().any(|tag| tag == "vs")
                }) =>
            {
                "行う"
            }
            _ => "行く",
        },
        // An object may be separated from 行っ by a location or instrument
        // marked with で. Stop at another predicate or a clause boundary.
        [.., ("で", _, _)]
            if argument
                .iter()
                .rev()
                .take(8)
                .take_while(|(_, pos, _)| !matches!(*pos, "VERB" | "PUNCT" | "AUX" | "SCONJ"))
                .any(|(form, _, _)| *form == "を") =>
        {
            let left: String = previous.iter().map(|t| t.0).collect();
            if crate::reference::readings::action_support(&left) >= 80 {
                "行う"
            } else {
                "行く"
            }
        }
        // Require positive evidence of an activity.
        _ => "行く",
    }
}

/// Character offsets, matching the dictionary and egui. Reset recurrent
/// context at whitespace and keep offsets in the original query.
pub fn analyze(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut offset = 0;
    for line in text.split(char::is_whitespace) {
        let mut units = MODEL.analyze(line);
        for i in 0..units.len() {
            if matches!(units[i], ("行っ", "VERB", _)) {
                units[i].2 = iku_or_okonau(&units[..i]).to_owned();
            }
        }
        for (form, pos, lemma) in units {
            let start = offset;
            offset += form.chars().count();
            tokens.push(Token {
                range: start..offset,
                pos,
                lemma,
            });
        }
        offset += 1;
    }
    tokens
}

fn script(c: char) -> usize {
    match c {
        'ぁ'..='ゟ' => 1,
        'ァ'..='ヿ' | 'ｦ'..='ﾟ' => 2,
        '一'..='鿿' | '々' => 3,
        _ if c.is_numeric() => 4,
        _ if c.is_alphabetic() => 5,
        _ => 6,
    }
}

fn script_v2(c: char) -> usize {
    if matches!(c, '々' | 'ゝ' | 'ゞ' | 'ヽ' | 'ヾ') {
        return 7;
    }
    if matches!(c, 'ー' | 'ｰ') {
        return 5;
    }
    if matches!(
        c,
        '。' | '、'
            | '．'
            | '，'
            | '！'
            | '？'
            | '「'
            | '」'
            | '『'
            | '』'
            | '（'
            | '）'
            | '('
            | ')'
            | '['
            | ']'
            | '【'
            | '】'
            | '〈'
            | '〉'
            | '《'
            | '》'
            | '・'
            | '…'
            | '―'
            | '：'
            | '；'
            | ','
            | '.'
            | '!'
            | '?'
            | ':'
            | ';'
            | '"'
            | '\''
            | '“'
            | '”'
            | '‘'
            | '’'
            | '‐'
            | '-'
            | '～'
            | '〜'
    ) {
        return 11;
    }
    if matches!(
        c,
        'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'っ' | 'ゃ' | 'ゅ' | 'ょ' | 'ゎ' | 'ゕ' | 'ゖ'
    ) {
        return 2;
    }
    if ('ぁ'..='ゟ').contains(&c) {
        return 1;
    }
    if matches!(
        c,
        'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ッ' | 'ャ' | 'ュ' | 'ョ' | 'ヮ' | 'ヵ' | 'ヶ'
    ) || ('ｧ'..='ｯ').contains(&c)
    {
        return 4;
    }
    if ('ァ'..='ヿ').contains(&c) || ('ｦ'..='ﾟ').contains(&c) {
        return 3;
    }
    if matches!(
        c,
        '〇' | '一'
            | '二'
            | '三'
            | '四'
            | '五'
            | '六'
            | '七'
            | '八'
            | '九'
            | '十'
            | '百'
            | '千'
            | '万'
            | '億'
            | '兆'
    ) {
        return 9;
    }
    if ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c) {
        return 6;
    }
    if c.is_ascii_digit() || ('０'..='９').contains(&c) {
        return 8;
    }
    if c.is_ascii_alphabetic() || ('Ａ'..='Ｚ').contains(&c) || ('ａ'..='ｚ').contains(&c) {
        return 10;
    }
    12
}

fn f16_to_f32(bits: u16) -> Result<f32, Box<dyn std::error::Error>> {
    let sign = u32::from(bits >> 15) << 31;
    let exp = (bits >> 10) & 0x1f;
    let mant = u32::from(bits & 0x03ff);
    if exp == 0x1f {
        return Err("Invalid non-finite fp16 weight in KM02 model".into());
    }
    let val = if exp == 0 {
        let mag = (mant as f32) * (1.0 / 16_777_216.0);
        if sign != 0 { -mag } else { mag }
    } else {
        f32::from_bits(sign | ((u32::from(exp) + 112) << 23) | (mant << 13))
    };
    Ok(val)
}

fn silu(x: f32) -> f32 {
    x * sigmoid(x)
}

fn layer_norm_inplace(row: &mut [f32], ln: &LayerNorm) {
    let n = row.len() as f32;
    let mean = row.iter().sum::<f32>() / n;
    let var = row.iter().map(|&v| (v - mean) * (v - mean)).sum::<f32>() / n;
    let inv = 1.0 / (var + 1e-5).sqrt();
    for ((v, &w), &b) in row.iter_mut().zip(&ln.weight).zip(&ln.bias) {
        *v = (*v - mean) * inv * w + b;
    }
}

struct Conv1d {
    out_dim: usize,
    offset: usize,
    kernel: usize,
    weight: Vec<f32>,
    bias: Vec<f32>,
}

fn conv1d_into(out: &mut [f32], x: &[f32], n: usize, in_dim: usize, conv: &Conv1d) {
    let pad = (conv.kernel / 2) as isize;
    let kw = in_dim * conv.out_dim;
    for i in 0..n {
        let dst = &mut out[i * in_dim + conv.offset..i * in_dim + conv.offset + conv.out_dim];
        dst.copy_from_slice(&conv.bias);
        for ki in 0..conv.kernel {
            let src = i as isize + ki as isize - pad;
            if src >= 0 && (src as usize) < n {
                let s = src as usize;
                accumulate(
                    dst,
                    &x[s * in_dim..(s + 1) * in_dim],
                    &conv.weight[ki * kw..(ki + 1) * kw],
                );
            }
        }
    }
}

fn bilstm_pair(x: &[f32], n: usize, fwd: &LstmLayer, bwd: &LstmLayer) -> Vec<f32> {
    let h = fwd.hidden_size;
    let gates_len = 4 * h;
    let width = fwd.input_size;
    let mut out = vec![0.0f32; n * 2 * h];
    let mut cell = vec![0.0f32; h];
    let mut hidden = vec![0.0f32; h];
    let mut gates = vec![0.0f32; gates_len];
    for (direction, layer) in [(0, fwd), (1, bwd)] {
        cell.fill(0.0);
        hidden.fill(0.0);
        for t in 0..n {
            let i = if direction == 0 { t } else { n - t - 1 };
            gates.copy_from_slice(&layer.bias);
            accumulate(
                &mut gates,
                &x[i * width..(i + 1) * width],
                &layer.weight_ih,
            );
            accumulate(&mut gates, &hidden, &layer.weight_hh);
            for k in 0..h {
                cell[k] = sigmoid(gates[h + k]) * cell[k]
                    + sigmoid(gates[k]) * gates[2 * h + k].tanh();
                hidden[k] = sigmoid(gates[3 * h + k]) * cell[k].tanh();
            }
            let start = (2 * i + direction) * h;
            out[start..start + h].copy_from_slice(&hidden);
        }
    }
    out
}

fn linear_into(out: &mut [f32], x: &[f32], layer: &Linear) {
    out.copy_from_slice(&layer.bias);
    accumulate(out, x, &layer.weight);
}

fn softmax_inplace(vals: &mut [f32]) {
    let max = vals.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.0f32;
    for v in vals.iter_mut() {
        *v = (*v - max).exp();
        sum += *v;
    }
    let inv = 1.0 / sum;
    for v in vals.iter_mut() {
        *v *= inv;
    }
}

fn boundaries_v2(logits: &[f32], n: usize, transitions: &[f32; 16]) -> Vec<(usize, usize)> {
    let mut back = vec![[0usize; 4]; n];
    let mut scores = [
        logits[0],
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
        logits[3],
    ];
    for i in 1..n {
        let row = &logits[i * 4..(i + 1) * 4];
        let last = scores;
        for (k, score) in scores.iter_mut().enumerate() {
            let a = if k == 0 || k == 3 { 2 } else { 0 };
            let va = last[a] + transitions[4 * a + k];
            let vb = last[a + 1] + transitions[4 * (a + 1) + k];
            let j = if va >= vb { a } else { a + 1 };
            *score = row[k] + if va >= vb { va } else { vb };
            back[i][k] = j;
        }
    }
    let mut tag = 2 + best(&scores[2..]);
    let mut tags = vec![0usize; n];
    for i in (0..n).rev() {
        tags[i] = tag;
        tag = back[i][tag];
    }
    let mut spans = Vec::new();
    let mut start = 0;
    for (i, &t) in tags.iter().enumerate() {
        if t >= 2 {
            spans.push((start, i));
            start = i + 1;
        }
    }
    spans
}

fn pos_viterbi(
    logits: &[f32],
    m: usize,
    num_tags: usize,
    start: &[f32],
    end: &[f32],
    trans: &[f32],
) -> Vec<usize> {
    let mut scores: Vec<f32> = start
        .iter()
        .zip(&logits[..num_tags])
        .map(|(s, e)| s + e)
        .collect();
    let mut last = vec![0.0f32; num_tags];
    let mut back = vec![0usize; m * num_tags];
    for t in 1..m {
        last.copy_from_slice(&scores);
        let row = &logits[t * num_tags..(t + 1) * num_tags];
        for (k, score) in scores.iter_mut().enumerate() {
            let mut best_j = 0;
            let mut best_v = f32::NEG_INFINITY;
            for (j, &lv) in last.iter().enumerate() {
                let cand = lv + trans[j * num_tags + k];
                if cand > best_v {
                    best_v = cand;
                    best_j = j;
                }
            }
            *score = row[k] + best_v;
            back[t * num_tags + k] = best_j;
        }
    }
    for (s, e) in scores.iter_mut().zip(end) {
        *s += e;
    }
    let mut tag = best(&scores);
    let mut path = vec![0usize; m];
    for t in (0..m).rev() {
        path[t] = tag;
        tag = back[t * num_tags + tag];
    }
    path
}

fn accumulate(out: &mut [f32], x: &[f32], weights: &[f32]) {
    let cols = out.len();
    if cols == 0 {
        return;
    }
    let n = x.len().min(weights.len() / cols);
    let mut i = 0;
    while i + 4 <= n {
        let (v0, v1, v2, v3) = (x[i], x[i + 1], x[i + 2], x[i + 3]);
        let r0 = &weights[i * cols..(i + 1) * cols];
        let r1 = &weights[(i + 1) * cols..(i + 2) * cols];
        let r2 = &weights[(i + 2) * cols..(i + 3) * cols];
        let r3 = &weights[(i + 3) * cols..(i + 4) * cols];
        for ((((y, &w0), &w1), &w2), &w3) in out.iter_mut().zip(r0).zip(r1).zip(r2).zip(r3) {
            *y += (v0 * w0 + v1 * w1) + (v2 * w2 + v3 * w3);
        }
        i += 4;
    }
    while i < n {
        let v = x[i];
        let row = &weights[i * cols..(i + 1) * cols];
        for (y, &w) in out.iter_mut().zip(row) {
            *y += v * w;
        }
        i += 1;
    }
}

fn take<'a>(weights: &mut &'a [f32], count: usize) -> &'a [f32] {
    let (data, rest) = weights.split_at(count);
    *weights = rest;
    data
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

// PyTorch packs gates in input, forget, cell, output order.
fn bilstm(x: &[f32], width: usize, weights: &mut &[f32]) -> Vec<f32> {
    let n = x.len() / width;
    let mut out = vec![0.; n * 2 * H];
    for direction in 0..2 {
        let input = take(weights, width * GATES);
        let recurrent = take(weights, H * GATES);
        let mut bias = [0.; GATES];
        bias.copy_from_slice(take(weights, GATES));
        for (b, v) in bias.iter_mut().zip(take(weights, GATES)) {
            *b += v;
        }
        let mut cell = [0.; H];
        let mut hidden = [0.; H];
        for t in 0..n {
            let i = if direction == 0 { t } else { n - t - 1 };
            let mut gates = bias;
            accumulate(&mut gates, &x[i * width..(i + 1) * width], input);
            accumulate(&mut gates, &hidden, recurrent);
            for k in 0..H {
                cell[k] =
                    sigmoid(gates[H + k]) * cell[k] + sigmoid(gates[k]) * gates[2 * H + k].tanh();
                hidden[k] = sigmoid(gates[3 * H + k]) * cell[k].tanh();
            }
            let start = (2 * i + direction) * H;
            out[start..start + H].copy_from_slice(&hidden);
        }
    }
    out
}

fn best(scores: &[f32]) -> usize {
    (1..scores.len()).fold(0, |i, j| if scores[j] > scores[i] { j } else { i })
}

// B, I, E, S. Each possible word boundary has exactly two legal predecessors.
fn boundaries(logits: &[Vec<f32>], transitions: &[f32]) -> Vec<usize> {
    let mut back = vec![[0; 4]; logits.len()];
    let mut scores = [
        logits[0][0],
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
        logits[0][3],
    ];
    for (i, row) in logits.iter().enumerate().skip(1) {
        let last = scores;
        for (k, score) in scores.iter_mut().enumerate() {
            let a = if k == 0 || k == 3 { 2 } else { 0 };
            let value = |j: usize| last[j] + transitions[4 * j + k];
            let j = if value(a) >= value(a + 1) { a } else { a + 1 };
            *score = row[k] + value(j);
            back[i][k] = j;
        }
    }
    let mut tag = 2 + best(&scores[2..]);
    let mut ends = Vec::new();
    for i in (0..logits.len()).rev() {
        if tag >= 2 {
            ends.push(i);
        }
        tag = back[i][tag];
    }
    ends.reverse();
    ends
}

impl Model {
    fn load(bytes: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        if bytes.starts_with(b"KM02") {
            return ModelV2::load(bytes).map(|m| Self::V2(Box::new(m)));
        }
        ModelV1::load(bytes).map(Self::V1)
    }

    fn analyze<'a, 'b>(&'a self, text: &'b str) -> Vec<(&'b str, &'a str, String)> {
        match self {
            Self::V1(m) => m.analyze(text),
            Self::V2(m) => m.analyze(text),
        }
    }
}

impl ModelV1 {
    fn load(bytes: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        if bytes.len() < 8 || !bytes.starts_with(b"KM01") {
            return Err("Expected a KM01 Japanese morphology model".into());
        }
        let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let (meta, data) = bytes[8..]
            .split_at_checked(size)
            .ok_or("Truncated vocabulary")?;
        let vocab: Vocab = serde_json::from_slice(meta)?;
        let (floats, remainder) = data.as_chunks::<4>();
        let expected = 16
            + (vocab.chars.len() + 1) * 112
            + 7 * 16
            + 2 * GATES * (5 * H + 4)
            + (2 * H + 1) * (4 + vocab.tags.len() + vocab.edits.len());
        if !remainder.is_empty()
            || floats.len() != expected
            || vocab.tags.is_empty()
            || vocab.edits.is_empty()
            || vocab
                .chars
                .values()
                .any(|&i| i == 0 || i > vocab.chars.len())
        {
            return Err("Inconsistent KM01 model dimensions".into());
        }
        let weights: Vec<_> = floats.iter().copied().map(f32::from_le_bytes).collect();
        if !weights.iter().all(|w| w.is_finite()) {
            return Err("Invalid KM01 weights".into());
        }
        Ok(Self { vocab, weights })
    }

    fn analyze<'a, 'b>(&'a self, text: &'b str) -> Vec<(&'b str, &'a str, String)> {
        if text.is_empty() {
            return vec![];
        }
        let v = &self.vocab;
        let mut weights = &self.weights[..];
        let transitions = take(&mut weights, 16);
        let chars = take(&mut weights, (v.chars.len() + 1) * 112);
        let scripts = take(&mut weights, 7 * 16);
        let mut input = Vec::new();
        let mut offsets = vec![0];
        for (i, c) in text.char_indices() {
            let start = v.chars.get(&c).copied().unwrap_or(0) * 112;
            input.extend_from_slice(&chars[start..start + 112]);
            let start = script(c) * 16;
            input.extend_from_slice(&scripts[start..start + 16]);
            offsets.push(i + c.len_utf8());
        }
        let first = bilstm(&input, H, &mut weights);
        let second = bilstm(&first, 2 * H, &mut weights);
        let split = 4 + v.tags.len();
        let width = split + v.edits.len();
        let matrix = take(&mut weights, width * 2 * H);
        assert_eq!(weights.len(), width);
        let (features, _) = second.as_chunks::<{ 2 * H }>();
        let logits: Vec<_> = features
            .iter()
            .map(|row| {
                let mut y = weights.to_vec();
                accumulate(&mut y, row, matrix);
                y
            })
            .collect();
        let mut start = 0;
        boundaries(&logits, transitions)
            .into_iter()
            .map(|i| {
                let form = &text[start..offsets[i + 1]];
                start = offsets[i + 1];
                let pos = &v.tags[best(&logits[i][4..split])];
                let (old, new) = &v.edits[best(&logits[i][split..])];
                let lemma = form
                    .strip_suffix(old)
                    .map_or_else(|| form.to_owned(), |s| format!("{s}{new}"));
                (form, pos.as_str(), lemma)
            })
            .collect()
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn f32_vec(&mut self, count: usize) -> Result<Vec<f32>, Box<dyn std::error::Error>> {
        let byte_len = count
            .checked_mul(4)
            .ok_or("KM02 f32 tensor size overflow")?;
        let (head, rest) = self
            .bytes
            .split_at_checked(byte_len)
            .ok_or("Truncated KM02 f32 payload")?;
        self.bytes = rest;
        let (chunks, rem) = head.as_chunks::<4>();
        debug_assert!(rem.is_empty());
        let mut out = Vec::with_capacity(count);
        for &c in chunks {
            let v = f32::from_le_bytes(c);
            if !v.is_finite() {
                return Err("Invalid non-finite f32 weight in KM02 model".into());
            }
            out.push(v);
        }
        Ok(out)
    }

    fn f16_vec(&mut self, count: usize) -> Result<Vec<f32>, Box<dyn std::error::Error>> {
        let byte_len = count
            .checked_mul(2)
            .ok_or("KM02 f16 tensor size overflow")?;
        let (head, rest) = self
            .bytes
            .split_at_checked(byte_len)
            .ok_or("Truncated KM02 f16 payload")?;
        self.bytes = rest;
        let (chunks, rem) = head.as_chunks::<2>();
        debug_assert!(rem.is_empty());
        let mut out = Vec::with_capacity(count);
        for &c in chunks {
            out.push(f16_to_f32(u16::from_le_bytes(c))?);
        }
        Ok(out)
    }
}

impl ModelV2 {
    fn load(bytes: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        if bytes.len() < 8 || !bytes.starts_with(b"KM02") {
            return Err("Expected a KM02 Japanese morphology model".into());
        }
        let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let (meta, data) = bytes[8..]
            .split_at_checked(size)
            .ok_or("Truncated KM02 metadata")?;
        let header: HeaderV2 = serde_json::from_slice(meta)?;
        let cfg = header.config;
        let in_dim = cfg.char_dim + cfg.script_dim + 2;
        let char_out = 2 * cfg.char_hidden;
        let word_out = 2 * cfg.word_hidden;
        let num_tags = header.tags.len();
        let num_edits = header.edits.len();
        if num_tags == 0
            || num_edits == 0
            || cfg.num_scripts == 0
            || cfg.conv3_dim + cfg.conv5_dim != in_dim
            || word_out != cfg.word_dim
            || header
                .chars
                .values()
                .any(|&i| i == 0 || i > header.chars.len())
            || !header.edits.iter().any(|(old, new)| old.is_empty() && new.is_empty())
        {
            return Err("Inconsistent KM02 model dimensions".into());
        }
        let mut r = Reader { bytes: data };
        // Part A: f32 vectors
        let seg_t_vec = r.f32_vec(16)?;
        let mut seg_transitions = [0.0f32; 16];
        seg_transitions.copy_from_slice(&seg_t_vec);
        let pos_start = r.f32_vec(num_tags)?;
        let pos_end = r.f32_vec(num_tags)?;
        let pos_trans = r.f32_vec(num_tags * num_tags)?;
        let conv3_b = r.f32_vec(cfg.conv3_dim)?;
        let conv5_b = r.f32_vec(cfg.conv5_dim)?;
        let c_b0 = r.f32_vec(4 * cfg.char_hidden)?;
        let c_b1 = r.f32_vec(4 * cfg.char_hidden)?;
        let c_b2 = r.f32_vec(4 * cfg.char_hidden)?;
        let c_b3 = r.f32_vec(4 * cfg.char_hidden)?;
        let seg_b = r.f32_vec(4)?;
        let span_b = r.f32_vec(cfg.word_dim)?;
        let w_b0 = r.f32_vec(4 * cfg.word_hidden)?;
        let w_b1 = r.f32_vec(4 * cfg.word_hidden)?;
        let pos_b = r.f32_vec(num_tags)?;
        let l1_b = r.f32_vec(cfg.lemma_dim)?;
        let l2_b = r.f32_vec(num_edits)?;
        let ln_conv = LayerNorm {
            weight: r.f32_vec(in_dim)?,
            bias: r.f32_vec(in_dim)?,
        };
        let ln_char = LayerNorm {
            weight: r.f32_vec(char_out)?,
            bias: r.f32_vec(char_out)?,
        };
        let ln_span = LayerNorm {
            weight: r.f32_vec(cfg.word_dim)?,
            bias: r.f32_vec(cfg.word_dim)?,
        };
        let ln_word = LayerNorm {
            weight: r.f32_vec(cfg.word_dim)?,
            bias: r.f32_vec(cfg.word_dim)?,
        };
        // Part B: f16 matrices
        let char_emb = r.f16_vec((header.chars.len() + 1) * cfg.char_dim)?;
        let script_emb = r.f16_vec(cfg.num_scripts * cfg.script_dim)?;
        let conv3 = Conv1d {
            out_dim: cfg.conv3_dim,
            offset: 0,
            kernel: 3,
            weight: r.f16_vec(3 * in_dim * cfg.conv3_dim)?,
            bias: conv3_b,
        };
        let conv5 = Conv1d {
            out_dim: cfg.conv5_dim,
            offset: cfg.conv3_dim,
            kernel: 5,
            weight: r.f16_vec(5 * in_dim * cfg.conv5_dim)?,
            bias: conv5_b,
        };
        let ch = cfg.char_hidden;
        let char_lstm = [
            LstmLayer {
                input_size: in_dim,
                hidden_size: ch,
                weight_ih: r.f16_vec(in_dim * 4 * ch)?,
                weight_hh: r.f16_vec(ch * 4 * ch)?,
                bias: c_b0,
            },
            LstmLayer {
                input_size: in_dim,
                hidden_size: ch,
                weight_ih: r.f16_vec(in_dim * 4 * ch)?,
                weight_hh: r.f16_vec(ch * 4 * ch)?,
                bias: c_b1,
            },
            LstmLayer {
                input_size: char_out,
                hidden_size: ch,
                weight_ih: r.f16_vec(char_out * 4 * ch)?,
                weight_hh: r.f16_vec(ch * 4 * ch)?,
                bias: c_b2,
            },
            LstmLayer {
                input_size: char_out,
                hidden_size: ch,
                weight_ih: r.f16_vec(char_out * 4 * ch)?,
                weight_hh: r.f16_vec(ch * 4 * ch)?,
                bias: c_b3,
            },
        ];
        let seg_head = Linear {
            weight: r.f16_vec(char_out * 4)?,
            bias: seg_b,
        };
        let span_proj = Linear {
            weight: r.f16_vec(3 * char_out * cfg.word_dim)?,
            bias: span_b,
        };
        let wh = cfg.word_hidden;
        let word_lstm = [
            LstmLayer {
                input_size: cfg.word_dim,
                hidden_size: wh,
                weight_ih: r.f16_vec(cfg.word_dim * 4 * wh)?,
                weight_hh: r.f16_vec(wh * 4 * wh)?,
                bias: w_b0,
            },
            LstmLayer {
                input_size: cfg.word_dim,
                hidden_size: wh,
                weight_ih: r.f16_vec(cfg.word_dim * 4 * wh)?,
                weight_hh: r.f16_vec(wh * 4 * wh)?,
                bias: w_b1,
            },
        ];
        let pos_head = Linear {
            weight: r.f16_vec(word_out * num_tags)?,
            bias: pos_b,
        };
        let lemma_fc1 = Linear {
            weight: r.f16_vec((word_out + num_tags) * cfg.lemma_dim)?,
            bias: l1_b,
        };
        let lemma_fc2 = Linear {
            weight: r.f16_vec(cfg.lemma_dim * num_edits)?,
            bias: l2_b,
        };
        if !r.bytes.is_empty() {
            return Err("Unexpected trailing bytes in KM02 model".into());
        }
        Ok(Self {
            chars: header.chars,
            tags: header.tags,
            edits: header.edits,
            cfg,
            in_dim,
            char_out,
            seg_transitions,
            pos_start,
            pos_end,
            pos_trans,
            char_emb,
            script_emb,
            conv3,
            conv5,
            ln_conv,
            char_lstm,
            ln_char,
            seg_head,
            span_proj,
            ln_span,
            word_lstm,
            ln_word,
            pos_head,
            lemma_fc1,
            lemma_fc2,
        })
    }

    fn analyze<'a, 'b>(&'a self, text: &'b str) -> Vec<(&'b str, &'a str, String)> {
        if text.is_empty() {
            return vec![];
        }
        let cfg = &self.cfg;
        let in_dim = self.in_dim;
        let char_out = self.char_out;
        let word_dim = cfg.word_dim;
        let num_tags = self.tags.len();
        let num_edits = self.edits.len();

        let mut offsets = Vec::with_capacity(text.len() + 1);
        let mut char_ids = Vec::with_capacity(text.len());
        let mut scripts = Vec::with_capacity(text.len());
        offsets.push(0usize);
        for (i, c) in text.char_indices() {
            char_ids.push(self.chars.get(&c).copied().unwrap_or(0));
            let s = script_v2(c);
            scripts.push(if s < cfg.num_scripts { s } else { 0 });
            offsets.push(i + c.len_utf8());
        }
        let n = char_ids.len();

        // 1. Char input embedding + script embedding + script transition flags
        let mut emb = Vec::with_capacity(n * in_dim);
        for i in 0..n {
            let cs = char_ids[i] * cfg.char_dim;
            emb.extend_from_slice(&self.char_emb[cs..cs + cfg.char_dim]);
            let ss = scripts[i] * cfg.script_dim;
            emb.extend_from_slice(&self.script_emb[ss..ss + cfg.script_dim]);
            emb.push(if i > 0 && scripts[i] == scripts[i - 1] {
                1.0
            } else {
                0.0
            });
            emb.push(if i + 1 < n && scripts[i] == scripts[i + 1] {
                1.0
            } else {
                0.0
            });
        }

        // 2. Multi-scale Conv1d + SiLU + Residual + LayerNorm
        let mut x_in = vec![0.0f32; n * in_dim];
        conv1d_into(&mut x_in, &emb, n, in_dim, &self.conv3);
        conv1d_into(&mut x_in, &emb, n, in_dim, &self.conv5);
        for i in 0..n {
            let row = &mut x_in[i * in_dim..(i + 1) * in_dim];
            let res = &emb[i * in_dim..(i + 1) * in_dim];
            for (v, &e) in row.iter_mut().zip(res) {
                *v = e + silu(*v);
            }
            layer_norm_inplace(row, &self.ln_conv);
        }

        // 3. 2-layer residual char BiLSTM
        let h1 = bilstm_pair(&x_in, n, &self.char_lstm[0], &self.char_lstm[1]);
        let mut h = bilstm_pair(&h1, n, &self.char_lstm[2], &self.char_lstm[3]);
        for i in 0..n {
            let row = &mut h[i * char_out..(i + 1) * char_out];
            let res = &h1[i * char_out..(i + 1) * char_out];
            for (v, &r) in row.iter_mut().zip(res) {
                *v += r;
            }
            layer_norm_inplace(row, &self.ln_char);
        }

        // 4. BIES CRF segmentation
        let mut seg_logits = vec![0.0f32; n * 4];
        for i in 0..n {
            let out_row = &mut seg_logits[i * 4..(i + 1) * 4];
            linear_into(out_row, &h[i * char_out..(i + 1) * char_out], &self.seg_head);
        }
        seg_logits[1] -= 1e4;
        seg_logits[2] -= 1e4;
        seg_logits[(n - 1) * 4] -= 1e4;
        seg_logits[(n - 1) * 4 + 1] -= 1e4;
        let spans = boundaries_v2(&seg_logits, n, &self.seg_transitions);
        let m = spans.len();

        // 5. Span encoder (only on decoded words)
        let mut span_feat = vec![0.0f32; 3 * char_out];
        let mut w = vec![0.0f32; m * word_dim];
        for (k, &(a, b)) in spans.iter().enumerate() {
            span_feat[..char_out].copy_from_slice(&h[a * char_out..(a + 1) * char_out]);
            span_feat[char_out..2 * char_out]
                .copy_from_slice(&h[b * char_out..(b + 1) * char_out]);
            let mean_dst = &mut span_feat[2 * char_out..];
            mean_dst.fill(0.0);
            for t in a..=b {
                for (dst, &val) in mean_dst.iter_mut().zip(&h[t * char_out..(t + 1) * char_out]) {
                    *dst += val;
                }
            }
            let inv = 1.0 / ((b - a + 1) as f32);
            for dst in mean_dst.iter_mut() {
                *dst *= inv;
            }
            let dst = &mut w[k * word_dim..(k + 1) * word_dim];
            linear_into(dst, &span_feat, &self.span_proj);
            for v in dst.iter_mut() {
                *v = silu(*v);
            }
            layer_norm_inplace(dst, &self.ln_span);
        }

        // 6. Residual word-level BiLSTM
        let mut u = bilstm_pair(&w, m, &self.word_lstm[0], &self.word_lstm[1]);
        for k in 0..m {
            let row = &mut u[k * word_dim..(k + 1) * word_dim];
            let res = &w[k * word_dim..(k + 1) * word_dim];
            for (v, &r) in row.iter_mut().zip(res) {
                *v += r;
            }
            layer_norm_inplace(row, &self.ln_word);
        }

        // 7. POS CRF Viterbi
        let mut pos_logits = vec![0.0f32; m * num_tags];
        for k in 0..m {
            linear_into(
                &mut pos_logits[k * num_tags..(k + 1) * num_tags],
                &u[k * word_dim..(k + 1) * word_dim],
                &self.pos_head,
            );
        }
        let pos_path = pos_viterbi(
            &pos_logits,
            m,
            num_tags,
            &self.pos_start,
            &self.pos_end,
            &self.pos_trans,
        );

        // 8. POS-conditioned bottleneck lemma edit head (only on decoded words)
        let mut lemma_in = vec![0.0f32; word_dim + num_tags];
        let mut lemma_h = vec![0.0f32; cfg.lemma_dim];
        let mut lemma_logits = vec![0.0f32; num_edits];
        let mut out = Vec::with_capacity(m);
        for (k, &(a, b)) in spans.iter().enumerate() {
            let form = &text[offsets[a]..offsets[b + 1]];
            lemma_in[..word_dim].copy_from_slice(&u[k * word_dim..(k + 1) * word_dim]);
            lemma_in[word_dim..].copy_from_slice(&pos_logits[k * num_tags..(k + 1) * num_tags]);
            softmax_inplace(&mut lemma_in[word_dim..]);
            linear_into(&mut lemma_h, &lemma_in, &self.lemma_fc1);
            for v in lemma_h.iter_mut() {
                *v = silu(*v);
            }
            linear_into(&mut lemma_logits, &lemma_h, &self.lemma_fc2);
            let mut best_i = 0usize;
            let mut best_score = f32::NEG_INFINITY;
            for (r_idx, (old, _)) in self.edits.iter().enumerate() {
                let s = lemma_logits[r_idx];
                if s > best_score && (old.is_empty() || form.ends_with(old.as_str())) {
                    best_score = s;
                    best_i = r_idx;
                }
            }
            let (old, new) = &self.edits[best_i];
            let lemma = form
                .strip_suffix(old.as_str())
                .map_or_else(|| form.to_owned(), |s| format!("{s}{new}"));
            out.push((form, self.tags[pos_path[k]].as_str(), lemma));
        }
        out
    }
}

#[test]
fn f16_conversion_matches_ieee754() {
    assert_eq!(f16_to_f32(0x0000).unwrap().to_bits(), 0.0f32.to_bits());
    assert_eq!(f16_to_f32(0x8000).unwrap().to_bits(), (-0.0f32).to_bits());
    assert_eq!(f16_to_f32(0x3c00).unwrap(), 1.0);
    assert_eq!(f16_to_f32(0xbc00).unwrap(), -1.0);
    assert_eq!(f16_to_f32(0x7bff).unwrap(), 65504.0);
    assert_eq!(f16_to_f32(0x0001).unwrap(), 2.0f32.powi(-24));
    assert_eq!(f16_to_f32(0x03ff).unwrap(), 1023.0 * 2.0f32.powi(-24));
    assert_eq!(f16_to_f32(0x8001).unwrap(), -(2.0f32.powi(-24)));
    assert!(f16_to_f32(0x7c00).is_err());
    assert!(f16_to_f32(0xfc00).is_err());
    assert!(f16_to_f32(0x7e00).is_err());
}

#[cfg(test)]
mod evaluation;

#[test]
fn offsets_follow_the_original_characters() {
    let text = "𠮷🐈\r\n　猫が魚を食べました。";
    let tokens = analyze(text);
    let eat = tokens.iter().find(|t| t.lemma == "食べる").unwrap();
    assert_eq!(eat.range, 9..11);
    assert_eq!(eat.pos, "VERB");
    assert!(
        tokens
            .iter()
            .all(|t| t.range.end <= 2 || t.range.start >= 5)
    );
    assert!(analyze("\t \n").is_empty());
}

#[test]
fn rejects_incomplete_model_files() {
    let bytes = BUNDLED;
    for n in [0, 7, 8, bytes.len() - 4, bytes.len() - 1] {
        assert!(Model::load(&bytes[..n]).is_err());
    }
}

#[test]
fn short_units_match_exported_tagger() {
    let model = Model::load(BUNDLED).unwrap();
    assert_eq!(
        model.analyze("猫が魚を食べました。"),
        [
            ("猫", "NOUN", "猫"),
            ("が", "ADP", "が"),
            ("魚", "NOUN", "魚"),
            ("を", "ADP", "を"),
            ("食べ", "VERB", "食べる"),
            ("まし", "AUX", "ます"),
            ("た", "AUX", "た"),
            ("。", "PUNCT", "。"),
        ]
        .map(|(form, pos, lemma)| (form, pos, lemma.to_owned()))
    );
}

#[test]
fn distinguish_motion_and_action_in_context() {
    let model = Model::load(BUNDLED).unwrap();
    for (sentence, lemma) in [("学校へ行った。", "行く"), ("実験を行った。", "行う")]
    {
        let words = model.analyze(sentence);
        assert!(
            words
                .iter()
                .any(|(form, pos, base)| *form == "行っ" && *pos == "VERB" && base == lemma),
            "{sentence} {words:?}"
        );
    }
}

#[test]
fn preserve_empty_single_and_unseen_input() {
    let model = Model::load(BUNDLED).unwrap();
    for text in ["", "猫", "𠮷", "猫🐈とABC３匹。"] {
        let words = model.analyze(text);
        assert!(words.iter().all(|(form, _, _)| !form.is_empty()));
        assert_eq!(words.iter().map(|w| w.0).collect::<String>(), text);
    }
}
