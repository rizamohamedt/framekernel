use crate::inference::Detection;

#[derive(Default)]
pub(crate) struct Tracker {
    previous: Vec<(u64, Detection)>,
    next_id: u64,
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> f64 {
    let area = |r: [f64; 4]| (r[2] - r[0]).max(0.) * (r[3] - r[1]).max(0.);
    let intersection = area([
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]);
    intersection / (area(a) + area(b) - intersection).max(f64::EPSILON)
}

impl Tracker {
    pub fn update(&mut self, detections: &[Detection]) -> Vec<u64> {
        let mut candidates = Vec::new();
        for (current, detection) in detections.iter().enumerate() {
            for (prior, (_, old)) in self.previous.iter().enumerate() {
                let score = overlap(old.r#box, detection.r#box);
                if old.class_id == detection.class_id && score >= 0.3 {
                    candidates.push((score, current, prior));
                }
            }
        }
        candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut used = vec![false; self.previous.len()];
        let mut ids = vec![0; detections.len()];
        for (_, current, prior) in candidates {
            if ids[current] == 0 && !used[prior] {
                ids[current] = self.previous[prior].0;
                used[prior] = true;
            }
        }
        for id in &mut ids {
            if *id == 0 {
                self.next_id += 1;
                *id = self.next_id;
            }
        }
        self.previous = ids
            .iter()
            .copied()
            .zip(detections.iter().cloned())
            .collect();
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn object(x: f64, class_id: u32) -> Detection {
        Detection {
            class_id,
            label: String::new(),
            score: 0.9,
            r#box: [x, 0., x + 10., 10.],
        }
    }
    #[test]
    fn follows_motion_and_keeps_matches_unique() {
        let mut tracker = Tracker::default();
        assert_eq!(tracker.update(&[object(0., 1), object(30., 1)]), [1, 2]);
        assert_eq!(
            tracker.update(&[object(32., 1), object(2., 1), object(1., 2)]),
            [2, 1, 3]
        );
        tracker.update(&[]);
        assert_eq!(tracker.update(&[object(2., 1)]), [4]);
    }
}
