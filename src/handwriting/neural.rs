//! CPU inference for the fixed network exported by tools/train_handwriting.py.
use super::Ink;
use egui::{Rect, Vec2};
use std::{borrow::Cow, sync::LazyLock};

pub(super) type Signature = [u64; 4];

struct Layer {
    bias: Cow<'static, [f32]>,
    weights: Cow<'static, [f32]>,
}

struct Model {
    labels: Vec<char>,
    variants: Vec<usize>,
    layers: [Layer; 5],
    adaptation: Option<Adaptation>,
}

// The two classifiers share the expensive convolutions and the 256 features
// used by personal profiles. A small network estimates the writing style.
struct Adaptation {
    hidden: Layer,
    style: Layer,
    modern: Layer,
}

static MODEL: LazyLock<Model> = LazyLock::new(|| {
    // The header is five bytes. Place three padding bytes before the file so
    // the following little-endian weights can be borrowed directly.
    #[repr(C, align(4))]
    struct Aligned<const N: usize>([u8; 3], [u8; N]);
    const DATA: &[u8] = include_bytes!("../../assets/ink-model.bin");
    static MODEL_BYTES: Aligned<{ DATA.len() }> =
        Aligned([0; 3], *include_bytes!("../../assets/ink-model.bin"));
    let data = &MODEL_BYTES.1;
    assert!(data.starts_with(b"KINK1") || data.starts_with(b"KINK2"));
    let words = data[5..].as_chunks::<4>().0;
    let count = u32::from_le_bytes(words[0]) as usize;
    let (labels, mut bytes) = words[1..].split_at(count);
    let mut labels: Vec<_> = labels
        .iter()
        .map(|&w| char::from_u32(u32::from_le_bytes(w)).unwrap())
        .collect();
    assert!(labels.is_sorted());
    let variants = (1..count)
        .rev()
        .filter(|&i| labels[i] == labels[i - 1])
        .collect();
    labels.dedup();
    let mut floats = |n| {
        let (slice, rest) = bytes.split_at(n);
        bytes = rest;
        if cfg!(target_endian = "little") {
            Cow::Borrowed(bytemuck::cast_slice(slice))
        } else {
            Cow::Owned(slice.iter().copied().map(f32::from_le_bytes).collect())
        }
    };
    let mut layer = |(inputs, outputs)| Layer {
        bias: floats(outputs),
        weights: floats(inputs * outputs),
    };
    let layers = [
        (9, 16),
        (9 * 16, 32),
        (9 * 32, 64),
        (576, 256),
        (256, count),
    ]
    .map(&mut layer);
    let adaptation = data.starts_with(b"KINK2").then(|| Adaptation {
        hidden: layer((256, 48)),
        style: layer((48, 1)),
        modern: layer((256, count)),
    });
    assert_eq!(layers[4].weights.len(), 256 * count);
    assert!(bytes.is_empty());
    Model {
        labels,
        variants,
        layers,
        adaptation,
    }
});

// Paint in a 4x supersampled square, matching the training renderer. Keep
// aspect ratio normalization consistent with the geometric matcher.
fn raster(ink: &Ink) -> [f32; 576] {
    let mut bounds = Rect::NOTHING;
    for &p in ink.iter().flatten() {
        bounds.extend_with(p);
    }
    let scale = bounds.size() * 0.45 + Vec2::splat(bounds.size().max_elem().max(0.001) * 0.55);
    let project = |p: egui::Pos2| (p - bounds.center()) / scale * 74. + Vec2::splat(48.);
    let mut pixels = [0.; 576];
    let mut covered = [false; 96 * 96];
    for path in ink {
        let mut a = project(path[0]);
        for &p in path {
            let b = project(p);
            let steps = (a - b).length().ceil().max(1.) as usize;
            for i in 1..=steps {
                let point = a + (b - a) * (i as f32 / steps as f32);
                let x = point.x.round() as usize;
                let y = point.y.round() as usize;
                for v in y - 2..=y + 2 {
                    for u in x - 2..=x + 2 {
                        let index = v * 96 + u;
                        if !covered[index] && (v.abs_diff(y) + u.abs_diff(x) < 4) {
                            covered[index] = true;
                            pixels[v / 4 * 24 + u / 4] += 1. / 16.;
                        }
                    }
                }
            }
            a = b;
        }
    }
    pixels
}

fn accumulate(outputs: &mut [f32], weights: &[f32], value: f32) {
    if value != 0. {
        for (dst, &w) in outputs.iter_mut().zip(weights) {
            *dst += w * value;
        }
    }
}

impl Layer {
    // 3x3 zero-padded convolution, ReLU and 2x2 max pool. All feature maps
    // are channels-last so each weight row and output pixel is contiguous.
    fn convolution<const N: usize>(&self, input: &[f32], side: usize) -> Vec<f32> {
        let channels = input.len() / (side * side);
        let mut pooled = vec![0.0_f32; side * side * N / 4];
        for y in 0..side {
            for x in 0..side {
                let mut sums = [0.; N];
                sums.copy_from_slice(&self.bias);
                for yy in y.saturating_sub(1)..=(y + 1).min(side - 1) {
                    for xx in x.saturating_sub(1)..=(x + 1).min(side - 1) {
                        let pixel = (yy * side + xx) * channels;
                        let kernel = ((yy + 1 - y) * 3 + xx + 1 - x) * channels;
                        for c in 0..channels {
                            let start = (kernel + c) * N;
                            accumulate(
                                &mut sums,
                                &self.weights[start..start + N],
                                input[pixel + c],
                            );
                        }
                    }
                }
                let dst = (y / 2 * (side / 2) + x / 2) * N;
                for c in 0..N {
                    pooled[dst + c] = pooled[dst + c].max(sums[c]);
                }
            }
        }
        pooled
    }

    fn dense(&self, input: &[f32]) -> Vec<f32> {
        let mut out = self.bias.to_vec();
        for (&value, weights) in input.iter().zip(self.weights.chunks_exact(out.len())) {
            accumulate(&mut out, weights, value);
        }
        out
    }
}

fn infer(pixels: &[f32]) -> (Vec<f32>, Signature) {
    let [a, b, c, hidden, output] = &MODEL.layers;
    let x = a.convolution::<16>(pixels, 24);
    let x = b.convolution::<32>(&x, 12);
    let x = c.convolution::<64>(&x, 6);
    let mut features = hidden.dense(&x);
    let mut signature = [0; 4];
    for (i, value) in features.iter_mut().enumerate() {
        *value = value.max(0.);
        if *value > 0. {
            signature[i / 64] |= 1 << (i % 64);
        }
    }
    let mut logits = output.dense(&features);
    if let Some(adapter) = &MODEL.adaptation {
        let mut hidden = adapter.hidden.dense(&features);
        for value in &mut hidden {
            *value = value.max(0.);
        }
        let style = adapter.style.dense(&hidden)[0];
        // Keep some influence from real handwriting even on template-like ink.
        let mix = 0.25 + 0.75 / (1. + (-style).exp());
        for (score, modern) in logits.iter_mut().zip(adapter.modern.dense(&features)) {
            *score += mix * (modern - *score);
        }
    }
    // Merge styles from the back so indices stay valid and each label votes once.
    for &i in &MODEL.variants {
        let score = logits.remove(i);
        logits[i - 1] = logits[i - 1].max(score);
    }
    (logits, signature)
}

pub(super) fn supports(ch: char) -> bool {
    MODEL.labels.binary_search(&ch).is_ok()
}

pub(super) fn predict(ink: &Ink) -> (Vec<(char, f32)>, Signature) {
    let (logits, signature) = infer(&raster(ink));
    let mut ranks: Vec<_> = MODEL.labels.iter().copied().zip(logits).collect();
    ranks.select_nth_unstable_by(24, |a, b| b.1.total_cmp(&a.1));
    ranks.truncate(24);
    ranks.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
    (ranks, signature)
}

#[test]
#[ignore = "requires the local test split generated by tools/train_styles.py"]
fn held_out_etl9b() {
    let records = std::fs::read("target/ink-training/etl9b-test.bin").unwrap();
    assert_eq!(records.len(), 60720 * 580);
    let [first, top8, _] = validation_hits(&records);
    assert!(first >= 54000 && top8 >= 59000);
}

#[test]
fn held_out_kuzushiji() {
    let records = include_bytes!("../../assets/ink-validation.bin");
    let count = records.len() / 580;
    let [first, top8, _] = validation_hits(records);
    assert!(count >= 45 && first * 10 >= count * 7 && top8 * 10 >= count * 9);
}

#[cfg(test)]
fn validation_hits(records: &[u8]) -> [usize; 3] {
    let (samples, remainder) = records.as_chunks::<580>();
    assert!(remainder.is_empty());
    let count = samples.len();
    let mut hits = [0; 3];
    for record in samples {
        let target = char::from_u32(u32::from_le_bytes(record[..4].try_into().unwrap())).unwrap();
        let pixels: Vec<_> = record[4..].iter().map(|&v| f32::from(v) / 255.).collect();
        let (logits, _) = infer(&pixels);
        let target_score = logits[MODEL.labels.binary_search(&target).unwrap()];
        assert!(logits.iter().all(|v| v.is_finite()));
        let rank = logits.iter().filter(|&&v| v > target_score).count();
        for (n, k) in hits.iter_mut().zip([1, 8, 16]) {
            *n += usize::from(rank < k);
        }
    }
    println!("Rust top 1/8/16 hits out of {count}: {hits:?}");
    hits
}
