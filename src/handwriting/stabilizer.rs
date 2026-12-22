use egui::Pos2;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stabilizer {
    Off,
    #[default]
    Light,
    Strong,
}

impl Stabilizer {
    /// Smooth one path in pad coordinates, leaving both pen endpoints fixed.
    pub fn smooth(self, path: &[Pos2]) -> Vec<Pos2> {
        if path.len() < 3 || self == Self::Off {
            return path.to_vec();
        }

        // Measure the window along the ink, independent of event frequency.
        let mut lengths = Vec::with_capacity(path.len());
        let mut total = 0.;
        lengths.push(total);
        for pair in path.windows(2) {
            total += pair[0].distance(pair[1]);
            lengths.push(total);
        }
        let sample = |distance: f32| {
            let i = lengths.partition_point(|&s| s < distance);
            if i == 0 {
                return path[0];
            }
            if i == path.len() {
                return path[i - 1];
            }
            let t = (distance - lengths[i - 1]) / (lengths[i] - lengths[i - 1]);
            path[i - 1].lerp(path[i], t)
        };

        // Symmetric weights avoid trailing behind the pointer. Taper the
        // window at either end, including at the live tip while drawing.
        const STEP: f32 = 0.005;
        let reach = if self == Self::Light { 6 } else { 13 };
        let mut result = path.to_vec();
        for i in 1..path.len() - 1 {
            let s = lengths[i];
            let n = reach.min((s.min(total - s) / STEP) as usize);
            if n == 0 {
                continue;
            }
            let radius = n as f32 * STEP;
            let incoming = path[i] - sample(s - radius);
            let outgoing = sample(s + radius) - path[i];
            // Two clean legs meeting at a sharp angle indicate an intentional
            // corner or hook. Jitter takes a less direct route on each side.
            if incoming.length().min(outgoing.length()) > 0.93 * radius
                && incoming.dot(outgoing) < 0.25 * radius * radius
            {
                continue;
            }
            let mut sum = path[i].to_vec2() * (n + 1) as f32;
            for j in 1..=n {
                let offset = j as f32 * STEP;
                let pair = sample(s - offset).to_vec2() + sample(s + offset).to_vec2();
                sum += pair * (n + 1 - j) as f32;
            }
            result[i] = (sum / ((n + 1) * (n + 1)) as f32).to_pos2();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn stronger_smoothing_reduces_wobble_and_keeps_endpoints() {
        let raw: Vec<_> = (0..=90)
            .map(|i| pos2(i as f32 / 100., 0.5 + 0.008 * (i as f32 * 0.9).sin()))
            .collect();
        let wobble = |path: &[Pos2]| path.iter().map(|p| (p.y - 0.5).abs()).sum::<f32>();
        let light = Stabilizer::Light.smooth(&raw);
        let strong = Stabilizer::Strong.smooth(&raw);
        assert_eq!(Stabilizer::Off.smooth(&raw), raw);
        assert!(wobble(&light) < wobble(&raw));
        assert!(wobble(&strong) < wobble(&light) * 0.7);
        for path in [&light, &strong] {
            assert_eq!(path.first(), raw.first());
            assert_eq!(path.last(), raw.last());
        }
    }

    #[test]
    fn taps_corners_and_short_hooks_survive() {
        let path = [pos2(0.4, 0.1), pos2(0.4, 0.8), pos2(0.37, 0.77)];
        for n in 0..=path.len() {
            assert_eq!(Stabilizer::Strong.smooth(&path[..n]), &path[..n]);
        }
        let corner = [pos2(0.1, 0.2), pos2(0.8, 0.2), pos2(0.8, 0.9)];
        assert_eq!(Stabilizer::Light.smooth(&corner), corner);
    }
}
