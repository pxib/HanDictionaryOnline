//! Local single-character recognition. The templates are adapted from KanjiVG
//! (Ulrich Apel, CC BY-SA 3.0, https://kanjivg.tagaini.net/).
use egui::{Pos2, Rect, Vec2, pos2};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};
mod neural;
mod stabilizer;
pub use stabilizer::Stabilizer;

pub type Ink = Vec<Vec<Pos2>>;

// Stroke previews and recognition templates cover the same characters.
// Check eligibility without initializing the recognizer on the dashboard.
pub const CURVE_INDEX: &[[u8; 8]] = include_bytes!(concat!(env!("OUT_DIR"), "/curves.index"))
    .as_chunks::<8>()
    .0;

pub fn curve_offset(ch: char) -> Option<usize> {
    let i = CURVE_INDEX
        .binary_search_by_key(&(ch as u32), |row| {
            u32::from_le_bytes(row[..4].try_into().unwrap())
        })
        .ok()?;
    Some(u32::from_le_bytes(CURVE_INDEX[i][4..].try_into().unwrap()) as usize)
}

// Keep only the grid cells for the coarse pass. Re-sample the original
// byte coordinates for just the 192 candidates that reach trajectory scoring.
struct Template {
    ch: char,
    strokes: u8,
    paths: &'static [u8],
    cells: Box<[u16]>,
}

fn read_paths(bytes: &mut &[u8], strokes: u8) -> Ink {
    (0..strokes)
        .map(|_| {
            let points = usize::from(bytes[0]);
            let (path, rest) = bytes[1..].split_at(points * 2);
            *bytes = rest;
            path.as_chunks::<2>()
                .0
                .iter()
                .map(|&[x, y]| pos2(f32::from(x), f32::from(y)))
                .collect()
        })
        .collect()
}

static TEMPLATES: LazyLock<Vec<Template>> = LazyLock::new(|| {
    let mut bytes = include_bytes!(concat!(env!("OUT_DIR"), "/strokes.bin")).as_slice();
    let mut templates = Vec::with_capacity(6608);
    while !bytes.is_empty() {
        let ch = char::from_u32(u32::from_le_bytes(bytes[..4].try_into().unwrap())).unwrap();
        let strokes = bytes[4];
        bytes = &bytes[5..];
        let start = bytes;
        let ink = read_paths(&mut bytes, strokes);
        let paths = &start[..start.len() - bytes.len()];
        let cells = Glyph::new(&ink)
            .samples
            .iter()
            .map(|p| p.cell() as u16)
            .collect();
        templates.push(Template {
            ch,
            strokes,
            paths,
            cells,
        });
    }
    templates
});

struct Glyph {
    samples: Vec<Sample>,
    strokes: usize,
}

struct Sample {
    at: Pos2,
    dir: Vec2,
    end: bool,
}

impl Glyph {
    fn new(ink: &Ink) -> Self {
        // Partly equalize the axes to tolerate narrow/wide writing without
        // amplifying tiny deviations in a nearly horizontal or vertical line.
        let mut bounds = Rect::NOTHING;
        for &p in ink.iter().flatten() {
            bounds.extend_with(p);
        }
        let longest = bounds.size().max_elem().max(0.001);
        let scale = Vec2::splat(0.55 * longest) + bounds.size() * 0.45;
        let normalize = |p: Pos2| ((p - bounds.center()) / scale + Vec2::splat(0.5)).to_pos2();
        let length = |path: &[Pos2]| {
            path.windows(2)
                .map(|w| normalize(w[0]).distance(normalize(w[1])))
                .sum::<f32>()
        };
        let total: f32 = ink.iter().map(|s| length(s)).sum();
        // Sample by distance, independent of drawing speed or frame rate.
        let step = (total / 160.).max(0.075);
        let mut samples = Vec::new();
        for path in ink {
            let len = length(path);
            let n = (len / step).round().max(1.) as usize;
            let mut from = normalize(path[0]);
            let mut traversed = 0.;
            let mut next = 1;
            for pair in path.windows(2) {
                let a = normalize(pair[0]);
                let b = normalize(pair[1]);
                let span = a.distance(b);
                while next < n && traversed + span >= len * next as f32 / n as f32 {
                    let to = a.lerp(b, (len * next as f32 / n as f32 - traversed) / span);
                    samples.push(Sample::between(from, to, false));
                    from = to;
                    next += 1;
                }
                traversed += span;
            }
            samples.push(Sample::between(
                from,
                normalize(*path.last().unwrap()),
                true,
            ));
        }
        Self {
            samples,
            strokes: ink.len(),
        }
    }
}

impl Sample {
    fn between(a: Pos2, b: Pos2, end: bool) -> Self {
        Self {
            at: a.lerp(b, 0.5),
            dir: (b - a).normalized(),
            end,
        }
    }

    // Shape matching ignores pen direction and order, so reversing or
    // rearranging strokes does not eliminate a good visual match.
    fn distance(&self, other: &Self) -> f32 {
        self.at.distance_sq(other.at) + 0.045 * (1. - self.dir.dot(other.dir).abs())
    }

    fn cell(&self) -> usize {
        let coord = |v: f32| (v.clamp(0., 1.) * (GRID - 1) as f32).round() as usize;
        let angle = (self.dir.angle() * ANGLES as f32 / std::f32::consts::PI).round() as isize;
        let angle = angle.rem_euclid(ANGLES as isize) as usize;
        (angle * GRID + coord(self.at.y)) * GRID + coord(self.at.x)
    }
}

// Cache nearest ink distances by position and orientation for the first pass.
const GRID: usize = 20;
const ANGLES: usize = 8;

fn shape_scores(input: &Glyph) -> Vec<(f32, char, &'static Template)> {
    let mut field = vec![0.09f32; GRID * GRID * ANGLES];
    for angle in 0..ANGLES {
        let dir = Vec2::angled(std::f32::consts::PI * angle as f32 / ANGLES as f32);
        for y in 0..GRID {
            for x in 0..GRID {
                let at = pos2(x as f32, y as f32) / (GRID - 1) as f32;
                let cell = Sample {
                    at,
                    dir,
                    end: false,
                };
                let index = (angle * GRID + y) * GRID + x;
                for point in &input.samples {
                    field[index] = field[index].min(cell.distance(point));
                }
            }
        }
    }
    TEMPLATES
        .iter()
        .map(|glyph| {
            let score = glyph
                .cells
                .iter()
                .map(|&i| field[usize::from(i)])
                .sum::<f32>();
            // Extra ink can be a connecting stroke. Missing ink is less likely.
            let ratio = glyph.cells.len() as f32 / input.samples.len() as f32;
            let size = (ratio - 1.).abs().min(2.) * if ratio > 1. { 0.022 } else { 0.009 };
            let strokes = usize::from(glyph.strokes);
            let count = strokes.abs_diff(input.strokes) as f32 / strokes.max(input.strokes) as f32;
            (
                score / glyph.cells.len() as f32 + size + 0.002 * count,
                glyph.ch,
                glyph,
            )
        })
        .collect()
}

// Dynamic time warping with gaps. At a template pen lift it is inexpensive
// to keep the pen down and travel to the start of the next stroke.
fn trajectory(input: &Glyph, template: &Glyph) -> f32 {
    let mut row = vec![f32::INFINITY; template.samples.len() + 1];
    row[0] = 0.;
    for p in &input.samples {
        let mut diagonal = row[0];
        row[0] = f32::INFINITY;
        for (j, q) in template.samples.iter().enumerate() {
            let above = row[j + 1];
            let cost = p.at.distance_sq(q.at) + 0.035 * (1. - p.dir.dot(q.dir));
            let align = cost + diagonal.min(row[j].min(above) + 0.004);
            // Only travel *between* strokes can be a connector. A separate
            // final stroke is often the difference between two characters.
            let bridge = if q.end && j + 1 < template.samples.len() && !p.end {
                0.011
            } else {
                0.052
            };
            row[j + 1] = align.min(above + bridge).min(row[j] + 0.055);
            diagonal = above;
        }
    }
    row[template.samples.len()] / input.samples.len().max(template.samples.len()) as f32
}

fn geometric(ink: &Ink) -> Vec<(char, f32)> {
    let input = Glyph::new(ink);
    let mut matches = shape_scores(&input);
    const SHORTLIST: usize = 192;
    matches.select_nth_unstable_by(SHORTLIST, |a, b| a.0.total_cmp(&b.0));
    matches.truncate(SHORTLIST);
    for (score, _, candidate) in &mut matches {
        let mut paths = candidate.paths;
        let template = Glyph::new(&read_paths(&mut paths, candidate.strokes));
        // Balance ink coverage with per-stroke coverage so short marks
        // (the bar in 本, or dakuten on kana) still affect the ranking.
        let mut reverse = 0.;
        for stroke in input.samples.split_inclusive(|p| p.end) {
            let error = stroke
                .iter()
                .map(|p| {
                    template
                        .samples
                        .iter()
                        .map(|q| p.distance(q))
                        .fold(0.06, f32::min)
                })
                .sum::<f32>();
            reverse += error
                * (0.5 / input.samples.len() as f32 + 0.5 / (stroke.len() * input.strokes) as f32);
        }
        let shape = *score + reverse;
        let path = trajectory(&input, &template);
        // Let an excellent shape survive even when stroke order differs.
        *score = (shape * 0.55 + path * 0.75).min(shape * 1.35 + 0.003);
    }
    matches.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    matches
        .into_iter()
        .take(24)
        .map(|(error, ch, _)| (ch, error))
        .collect()
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Example {
    ch: char,
    signature: neural::Signature,
}

// One profile per local library. An example stores the 256 activation signs,
// never the pen path. Ignore old signatures after changing the feature model.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub disabled: bool,
    pub stabilizer: Stabilizer,
    #[serde(rename = "ink_v2", skip_serializing_if = "Vec::is_empty")]
    examples: Vec<Example>,
}

impl Profile {
    pub fn clear(&mut self) {
        self.examples.clear();
    }

    pub fn len(&self) -> usize {
        self.examples.len()
    }

    pub fn learn(&mut self, examples: impl IntoIterator<Item = Example>) {
        if self.disabled {
            return;
        }
        for example in examples {
            // A correction to an identical shape supersedes the previous choice.
            self.examples.retain(|e| e.signature != example.signature);
            self.examples.push(example);
        }
        self.examples
            .drain(..self.examples.len().saturating_sub(512));
    }
}

#[derive(Default)]
pub struct Recognition {
    scores: BTreeMap<char, f32>,
    signature: neural::Signature,
    close_matches: Vec<(char, bool)>,
}

impl Recognition {
    /// Quiz users cannot pick from the dictionary's candidate grid. Resolve
    /// ambiguous shapes using pen lifts, without consulting the answer key.
    pub fn quiz_guess(&self, profile: &Profile) -> Option<char> {
        let ranked = self.scored(profile, None, None);
        let &(first, score) = ranked.first()?;
        // Keep personal selections and clear winners. Only reconsider a
        // close contender whose stroke count differs from the drawing.
        if self.scores.get(&first) != Some(&score) || !self.close_matches.contains(&(first, false))
        {
            return Some(first);
        }
        Some(
            ranked
                .iter()
                .take(4)
                .map(|&(ch, _)| ch)
                .find(|&ch| self.close_matches.contains(&(ch, true)))
                .unwrap_or(first),
        )
    }

    pub fn example(&self, ch: char) -> Example {
        Example {
            ch,
            signature: self.signature,
        }
    }

    pub fn ranked(&self, profile: &Profile, left: Option<char>, right: Option<char>) -> Vec<char> {
        self.scored(profile, left, right)
            .into_iter()
            .take(16)
            .map(|(ch, _)| ch)
            .collect()
    }

    fn scored(
        &self,
        profile: &Profile,
        left: Option<char>,
        right: Option<char>,
    ) -> Vec<(char, f32)> {
        let mut scores = self.scores.clone();
        // Small context bonus only for actual dictionary pairs at the caret.
        if left.is_some() || right.is_some() {
            for (&ch, score) in &mut scores {
                if left.is_some_and(|prev| crate::pitch::known_pair(prev, ch))
                    || right.is_some_and(|next| crate::pitch::known_pair(ch, next))
                {
                    *score += 0.24;
                }
            }
        }
        if !profile.disabled {
            let mut personal = BTreeMap::<char, f32>::new();
            for e in &profile.examples {
                let distance: u32 = self
                    .signature
                    .iter()
                    .zip(e.signature)
                    .map(|(a, b)| (a ^ b).count_ones())
                    .sum();
                if distance < 48 {
                    let similarity = 1. - distance as f32 / 48.;
                    let boost = personal.entry(e.ch).or_default();
                    *boost = boost.max(2.2 * similarity * similarity);
                }
            }
            for (ch, bonus) in personal {
                *scores.entry(ch).or_default() += bonus;
            }
        }
        let mut ranks: Vec<_> = scores.into_iter().collect();
        ranks.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        ranks
    }
}

pub fn recognize(ink: &Ink) -> Recognition {
    if ink.is_empty() || ink.iter().any(Vec::is_empty) {
        return Recognition::default();
    }
    let shape = geometric(ink);
    let (visual, signature) = neural::predict(ink);
    let mut scores = BTreeMap::new();
    let confidence = ((visual[0].1 - visual[1].1) / 8.).clamp(0., 1.);
    // A very cursive form can have no close stroke template. When the
    // classifier is confident, taper the vote of a poor geometric match.
    let shape_weight = 1. - confidence * ((shape[0].1 - 0.020) / 0.020).clamp(0., 0.4);
    // Relative ranks are comparable across the two systems. Use the gap to
    // the best fit to break ties and keep strong single-source proposals.
    for (rank, &(ch, error)) in shape.iter().enumerate() {
        let fit = 1. / (1. + 38. * (error - shape[0].1));
        scores.insert(
            ch,
            shape_weight * (0.65 + 0.35 * fit) / (1. + 0.28 * rank as f32),
        );
    }
    // The classifier must choose a lookalike for characters outside its
    // vocabulary. Give the best template up to one missing vote, proportional
    // to how much worse the next fit is. A tie gets no extra weight.
    let (best, error) = shape[0];
    if !neural::supports(best) {
        let gap = (shape[1].1 - error) / error.max(f32::EPSILON);
        *scores.entry(best).or_default() += gap.min(1.);
    }
    for (rank, &(ch, logit)) in visual.iter().enumerate() {
        let fit = 1. / (1. + 0.12 * (visual[0].1 - logit));
        *scores.entry(ch).or_default() +=
            (0.8 + 0.3 * confidence) * (0.65 + 0.35 * fit) / (1. + 0.32 * rank as f32);
    }
    // A count alone is weak evidence (joined strokes are common). Only
    // break ties between plausible matches from both recognition methods.
    let close_matches = shape
        .iter()
        .take(8)
        .filter_map(|&(ch, error)| {
            if error > shape[0].1 + 0.006
                || !visual
                    .iter()
                    .take(5)
                    .any(|&(label, logit)| label == ch && visual[0].1 - logit <= 5.)
            {
                return None;
            }
            let i = TEMPLATES.binary_search_by_key(&ch, |t| t.ch).ok()?;
            Some((ch, usize::from(TEMPLATES[i].strokes) == ink.len()))
        })
        .collect();
    Recognition {
        scores,
        signature,
        close_matches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Approximate pen paths for a wide 門 with a compact 耳 below it.
    fn handwritten_hear() -> Ink {
        let strokes: &[&[(i32, i32)]] = &[
            &[(69, 91), (69, 152), (63, 232), (63, 298)],
            &[
                (78, 91),
                (79, 87),
                (96, 80),
                (127, 75),
                (153, 74),
                (168, 77),
                (166, 98),
                (151, 164),
            ],
            &[(86, 135), (89, 131), (106, 129), (135, 129), (151, 133)],
            &[(77, 182), (108, 181), (142, 182)],
            &[(204, 85), (194, 129), (193, 163)],
            &[
                (206, 99),
                (217, 93),
                (238, 91),
                (269, 93),
                (279, 98),
                (286, 108),
                (288, 156),
                (283, 195),
                (272, 253),
                (263, 285),
                (253, 299),
                (233, 274),
            ],
            &[(213, 129), (222, 126), (237, 126), (253, 130)],
            &[(211, 172), (245, 170), (273, 174)],
            &[(111, 207), (115, 205), (195, 204), (220, 201), (229, 197)],
            &[(135, 216), (138, 258)],
            &[(202, 215), (201, 258), (196, 293)],
            &[(141, 231), (174, 224), (210, 220)],
            &[(144, 246), (170, 242), (182, 243)],
            &[(110, 269), (136, 266), (189, 255), (213, 252), (247, 252)],
        ];
        strokes
            .iter()
            .map(|path| {
                path.iter()
                    .map(|&(x, y)| pos2(x as f32 / 350., y as f32 / 350.))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn quiz_distinguishes_compact_ear_from_similar_gate_characters() {
        let profile = Profile::default();
        let ink = handwritten_hear();
        for level in [Stabilizer::Off, Stabilizer::Light, Stabilizer::Strong] {
            let smoothed = ink.iter().map(|stroke| level.smooth(stroke)).collect();
            let result = recognize(&smoothed);
            assert_eq!(result.quiz_guess(&profile), Some('聞'), "{level:?}");
        }
        let result = recognize(&ink);
        let mut personal = Profile::default();
        personal.learn([result.example('間')]);
        assert_eq!(result.quiz_guess(&personal), Some('間'));
        for ch in "聞閏間問開日目本木".chars() {
            let result = recognize(&template_ink(ch));
            assert_eq!(result.quiz_guess(&profile), Some(ch));
        }
    }

    fn template_ink(ch: char) -> Ink {
        let template = TEMPLATES.iter().find(|t| t.ch == ch).unwrap();
        let mut paths = template.paths;
        read_paths(&mut paths, template.strokes)
    }

    fn candidates(ink: &Ink) -> Vec<char> {
        recognize(ink).ranked(&Profile::default(), None, None)
    }

    #[test]
    #[ignore = "runs the full recognizer on all 6,608 templates"]
    fn simulated_pen_paths() {
        use rand::{Rng, SeedableRng, rngs::StdRng};

        // Exercise the actual pad rasterizer and combined ranking. Perturb
        // points before normalization, independently of the Python renderer.
        let mut rng = StdRng::seed_from_u64(731);
        let mut hits = [[0; 3]; 2];
        let mut totals = [0; 2];
        for template in TEMPLATES.iter() {
            let mut paths = template.paths;
            let mut ink = Ink::new();
            let slant = rng.random_range(-0.24..0.24);
            let slope = rng.random_range(-0.12..0.12);
            for mut stroke in read_paths(&mut paths, template.strokes) {
                let dx = rng.random_range(-5.0..5.0);
                let dy = rng.random_range(-5.0..5.0);
                for p in &mut stroke {
                    *p = pos2(
                        p.x + slant * p.y + dx + rng.random_range(-1.5..1.5),
                        p.y + slope * p.x + dy + rng.random_range(-1.5..1.5),
                    );
                }
                if let Some(last) = ink.last_mut()
                    && rng.random_bool(0.45)
                {
                    last.extend(stroke);
                } else {
                    ink.push(stroke);
                }
            }
            let results = candidates(&ink);
            let group = usize::from(neural::supports(template.ch));
            totals[group] += 1;
            for (count, k) in hits[group].iter_mut().zip([1, 8, 16]) {
                *count += usize::from(results[..k].contains(&template.ch));
            }
        }
        for (i, name) in ["Template only", "In both models"].iter().enumerate() {
            println!("{name} top 1/8/16 hits out of {}: {:?}", totals[i], hits[i]);
            assert!(hits[i][0] * 4 >= totals[i] * 3);
            assert!(hits[i][1] * 100 >= totals[i] * 99);
        }
    }

    fn check(expected: char, paths: &[&[(i32, i32)]]) {
        let ink = paths
            .iter()
            .map(|path| {
                path.iter()
                    .map(|&(x, y)| pos2(x as f32, y as f32))
                    .collect()
            })
            .collect();
        let results = candidates(&ink);
        assert!(
            results[..8].contains(&expected),
            "{expected} missing from {results:?}"
        );
    }

    #[test]
    fn learning_is_local_optional_bounded_and_reversible() {
        let shape = recognize(&vec![vec![pos2(0., 0.), pos2(1., 0.)]]);
        let mut alice = Profile::default();
        let bob = Profile::default();
        let original = shape.ranked(&bob, None, None);
        let chosen = original[5];
        alice.learn([shape.example(chosen)]);
        assert_eq!(shape.ranked(&alice, None, None)[0], chosen);
        assert_eq!(shape.ranked(&bob, None, None), original);
        alice.disabled = true;
        alice.learn([shape.example(original[1])]);
        assert_eq!(shape.ranked(&alice, None, None), original);
        alice.disabled = false;
        assert_eq!(shape.ranked(&alice, None, None)[0], chosen);
        alice.learn([shape.example(original[1])]);
        assert_eq!(alice.len(), 1);
        assert_eq!(shape.ranked(&alice, None, None)[0], original[1]);
        alice.learn((0..600).map(|n| Example {
            ch: '山',
            signature: [n, 0, 0, 0],
        }));
        assert_eq!(alice.len(), 512);
        alice.clear();
        assert_eq!(shape.ranked(&alice, None, None), original);
    }

    #[test]
    fn old_signatures_are_ignored_but_preferences_survive() {
        let profile: Profile = serde_json::from_str(
            r#"{"disabled":true,"stabilizer":"Strong","ink_v1":[{"ch":"山","signature":[1,2,3,4]}]}"#,
        )
        .unwrap();
        assert_eq!(profile.len(), 0);
        assert!(profile.disabled);
        assert_eq!(profile.stabilizer, Stabilizer::Strong);
    }

    #[test]
    fn contextual_ranking_uses_neighbors_without_personal_data() {
        let profile = Profile::default();
        let result = Recognition {
            scores: BTreeMap::from([('㐬', 0.9), ('本', 0.8)]),
            signature: [1; 4],
            ..Default::default()
        };
        assert_eq!(result.ranked(&profile, None, None)[0], '㐬');
        assert_eq!(result.ranked(&profile, Some('日'), None)[0], '本');
        assert_eq!(result.ranked(&profile, None, Some('当'))[0], '本');
    }

    #[test]
    fn embedded_coverage_and_taps() {
        assert_eq!(TEMPLATES.len(), 6608);
        assert!(candidates(&vec![]).is_empty());
        let dot = pos2(0.5, 0.5);
        assert_eq!(candidates(&vec![vec![dot, dot]]).len(), 16);
    }

    #[test]
    fn clear_template_match_beats_a_neural_lookalike() {
        // Two marks on the left of 决 distinguish it from 決.
        assert!(!neural::supports('决') && neural::supports('決'));
        let template = TEMPLATES.iter().find(|t| t.ch == '决').unwrap();
        let mut paths = template.paths;
        let ink = read_paths(&mut paths, template.strokes);
        assert_eq!(candidates(&ink)[0], '决');
    }

    #[test]
    fn cursive_light() {
        // Approximation of a joined 光 with the upper dots swept into
        // a loop and the legs drawn as a single return stroke.
        let points = [
            (206, 179),
            (210, 180),
            (213, 190),
            (216, 214),
            (222, 243),
            (221, 248),
            (215, 250),
            (206, 249),
            (168, 237),
            (152, 229),
            (162, 219),
            (175, 216),
            (212, 209),
            (249, 209),
            (263, 212),
            (263, 222),
            (255, 233),
            (240, 245),
            (217, 258),
            (192, 267),
            (120, 284),
            (169, 271),
            (202, 265),
            (219, 264),
            (179, 296),
            (147, 324),
            (132, 342),
            (127, 355),
            (139, 352),
            (172, 330),
            (216, 302),
            (230, 297),
            (236, 297),
            (244, 303),
            (257, 323),
            (267, 332),
            (282, 339),
            (308, 346),
        ];
        let path: Vec<_> = points
            .iter()
            .map(|&(x, y)| pos2(x as f32 / 316., y as f32 / 316.))
            .collect();
        for level in [Stabilizer::Off, Stabilizer::Light, Stabilizer::Strong] {
            for cuts in [&[][..], &[9, 14, 20, 23, 27], &[20, 27]] {
                let mut start = 0;
                let mut ink = Ink::new();
                for end in cuts.iter().copied().chain([path.len() - 1]) {
                    ink.push(level.smooth(&path[start..=end]));
                    start = end;
                }
                let results = candidates(&ink);
                assert_eq!(results[0], '光', "{level:?} {cuts:?} {results:?}");
            }
        }
    }

    #[test]
    fn light_and_lookalikes_keep_their_standard_form() {
        for ch in "光先火欠夫矢天米麦亥文虫".chars() {
            let template = TEMPLATES.iter().find(|t| t.ch == ch).unwrap();
            let mut paths = template.paths;
            let ink = read_paths(&mut paths, template.strokes);
            let results = candidates(&ink);
            assert_eq!(results[0], ch, "{ch} {results:?}");
        }
    }

    #[test]
    fn cursive_pen_paths() {
        // Freehand approximations of the shapes in the historical validation
        // slice, including turns that replace entire components.
        type Path = &'static [&'static [(i32, i32)]];
        let paths: [(char, Path); 5] = [
            (
                '山',
                &[&[
                    (5, 2),
                    (8, 1),
                    (10, 2),
                    (9, 9),
                    (5, 11),
                    (4, 13),
                    (4, 18),
                    (4, 15),
                    (8, 16),
                    (14, 15),
                    (16, 14),
                    (15, 11),
                    (13, 11),
                    (11, 15),
                ]],
            ),
            (
                'え',
                &[&[
                    (9, 0),
                    (7, 3),
                    (8, 4),
                    (4, 8),
                    (4, 10),
                    (9, 9),
                    (7, 13),
                    (3, 19),
                    (7, 13),
                    (9, 17),
                    (11, 19),
                    (16, 19),
                ]],
            ),
            (
                '年',
                &[
                    &[
                        (12, 0),
                        (12, 2),
                        (10, 5),
                        (7, 6),
                        (3, 11),
                        (4, 16),
                        (6, 19),
                        (9, 18),
                        (13, 15),
                        (14, 11),
                        (12, 8),
                        (10, 7),
                        (10, 5),
                    ],
                    &[(13, 11), (16, 13)],
                ],
            ),
            (
                '書',
                &[
                    &[(11, 0), (12, 3), (9, 4), (15, 5), (4, 9)],
                    &[(12, 4), (10, 11), (12, 13), (7, 15)],
                    &[(7, 16), (9, 19), (8, 16), (14, 16), (13, 18), (10, 19)],
                ],
            ),
            (
                '時',
                &[
                    &[(0, 6), (2, 8), (2, 17), (2, 11), (8, 6), (9, 11), (6, 12)],
                    &[(8, 3), (10, 6), (18, 3)],
                    &[(14, 1), (14, 5), (18, 10), (18, 15), (13, 16), (12, 19)],
                ],
            ),
        ];
        for (ch, strokes) in paths {
            let ink = strokes
                .iter()
                .map(|s| s.iter().map(|&(x, y)| pos2(x as f32, y as f32)).collect())
                .collect();
            let results = candidates(&ink);
            assert!(results[..4].contains(&ch), "{ch} missing from {results:?}");
        }
    }

    #[test]
    fn joined_strokes() {
        check(
            '山',
            &[
                &[(49, 12), (47, 82)],
                &[(17, 35), (14, 84), (78, 80), (85, 31)],
            ],
        );
        check(
            '語',
            &[
                &[(14, 6), (25, 12)],
                &[(3, 25), (37, 21), (10, 37), (30, 34), (9, 49), (29, 46)],
                &[(9, 62), (7, 90), (10, 62), (29, 59), (27, 86), (7, 88)],
                &[(43, 12), (90, 8), (64, 11), (51, 48)],
                &[(45, 30), (80, 28), (76, 48)],
                &[(35, 52), (95, 48)],
                &[(46, 64), (42, 92), (47, 63), (86, 60), (82, 89), (44, 91)],
            ],
        );
        check(
            '日',
            &[
                &[(24, 20), (22, 87), (29, 19), (78, 15), (76, 84), (24, 85)],
                &[(26, 53), (73, 48)],
            ],
        );
        check(
            '木',
            &[
                &[(12, 35), (84, 33)],
                &[
                    (55, 10),
                    (47, 95),
                    (51, 38),
                    (39, 58),
                    (9, 84),
                    (50, 38),
                    (73, 68),
                    (92, 80),
                ],
            ],
        );
        check(
            'あ',
            &[
                &[(19, 28), (34, 29), (73, 21), (42, 7), (32, 56), (36, 88)],
                &[
                    (65, 34),
                    (58, 53),
                    (37, 77),
                    (21, 85),
                    (12, 82),
                    (12, 69),
                    (24, 54),
                    (50, 43),
                    (71, 42),
                    (84, 52),
                    (85, 70),
                    (77, 83),
                    (63, 91),
                ],
            ],
        );
    }

    #[test]
    fn reordered_and_slanted() {
        check(
            '口',
            &[
                &[(6, 74), (71, 70)],
                &[(20, 19), (80, 15), (71, 74)],
                &[(17, 21), (9, 76)],
            ],
        );
        check('十', &[&[(22, 12), (17, 45)], &[(4, 27), (41, 25)]]);
        check(
            'カ',
            &[
                &[(8, 34), (78, 29), (67, 74), (59, 89), (46, 80)],
                &[(50, 9), (41, 45), (26, 72), (4, 89)],
            ],
        );
    }
}
