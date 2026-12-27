//! Shared CPU inference for the 24x24 printed and handwritten classifiers.
use std::borrow::Cow;

pub(super) type Signature = [u64; 4];

struct Layer {
    bias: Cow<'static, [f32]>,
    weights: Cow<'static, [f32]>,
}

pub(crate) struct Classifier {
    pub(crate) labels: Vec<char>,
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

impl Classifier {
    /// Both formats store a label count, UTF-32 labels, then aligned f32 layers.
    pub(crate) fn load(data: &'static [u8], adapted: bool) -> Self {
        let words = data.as_chunks::<4>().0;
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
        let adaptation = adapted.then(|| Adaptation {
            hidden: layer((256, 48)),
            style: layer((48, 1)),
            modern: layer((256, count)),
        });
        assert_eq!(layers[4].weights.len(), 256 * count);
        assert!(bytes.is_empty());
        Self {
            labels,
            variants,
            layers,
            adaptation,
        }
    }
    pub(crate) fn infer(&self, pixels: &[f32]) -> (Vec<f32>, Signature) {
        let [a, b, c, hidden, output] = &self.layers;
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
        if let Some(adapter) = &self.adaptation {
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
        for &i in &self.variants {
            let score = logits.remove(i);
            logits[i - 1] = logits[i - 1].max(score);
        }
        (logits, signature)
    }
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
