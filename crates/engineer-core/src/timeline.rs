//! Timeline: keyframed joint values over time.
//!
//! A keyframe stores a full snapshot of joint values (keys are
//! `"{robot}/{joint}"`, matching `JointValues` in the scene crate).
//! Sampling linearly interpolates between bracketing keyframes; a joint
//! missing from one side holds the other side's value rather than
//! extrapolating to zero.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Two times this close together are the same keyframe.
const TIME_EPSILON: f64 = 1e-6;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub time: f64,
    #[serde(default)]
    pub joint_values: HashMap<String, f32>,
}

/// An ordered set of keyframes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    #[serde(default)]
    pub keyframes: Vec<Keyframe>,
}

impl Timeline {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.keyframes.is_empty()
    }

    pub fn len(&self) -> usize {
        self.keyframes.len()
    }

    /// End time of the timeline (time of the last keyframe, or 0).
    pub fn duration(&self) -> f64 {
        self.keyframes.last().map(|k| k.time).unwrap_or(0.0)
    }

    pub fn times(&self) -> Vec<f64> {
        self.keyframes.iter().map(|k| k.time).collect()
    }

    /// Insert or replace a keyframe. Times clamp to >= 0.
    pub fn add(&mut self, time: f64, joint_values: HashMap<String, f32>) {
        let time = time.max(0.0);
        if let Some(existing) = self
            .keyframes
            .iter_mut()
            .find(|k| (k.time - time).abs() < TIME_EPSILON)
        {
            existing.joint_values = joint_values;
            return;
        }
        let pos = self.keyframes.partition_point(|k| k.time < time);
        self.keyframes.insert(pos, Keyframe { time, joint_values });
    }

    /// Remove the keyframe at `time` (within epsilon). Returns true if one existed.
    pub fn remove(&mut self, time: f64) -> bool {
        if let Some(pos) = self
            .keyframes
            .iter()
            .position(|k| (k.time - time).abs() < TIME_EPSILON)
        {
            self.keyframes.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.keyframes.clear();
    }

    /// Interpolated joint values at `time`.
    pub fn sample(&self, time: f64) -> HashMap<String, f32> {
        let Some(first) = self.keyframes.first() else {
            return HashMap::new();
        };
        if self.keyframes.len() == 1 || time <= first.time {
            return first.joint_values.clone();
        }
        let last = self.keyframes.last().expect("non-empty checked above");
        if time >= last.time {
            return last.joint_values.clone();
        }

        let upper = self.keyframes.partition_point(|k| k.time <= time);
        let (a, b) = (&self.keyframes[upper - 1], &self.keyframes[upper]);
        let span = b.time - a.time;
        let t = if span > TIME_EPSILON {
            ((time - a.time) / span).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };

        let mut out: HashMap<String, f32> = HashMap::new();
        for (key, va) in &a.joint_values {
            let vb = b.joint_values.get(key).copied().unwrap_or(*va);
            out.insert(key.clone(), va + (vb - va) * t);
        }
        for (key, vb) in &b.joint_values {
            if !out.contains_key(key) {
                out.insert(key.clone(), *vb);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, f32)]) -> HashMap<String, f32> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn keyframes_are_sorted_and_replaceable() {
        let mut tl = Timeline::new();
        tl.add(2.0, values(&[("a/j", 2.0)]));
        tl.add(1.0, values(&[("a/j", 1.0)]));
        assert_eq!(tl.times(), vec![1.0, 2.0]);
        tl.add(1.0, values(&[("a/j", 9.0)]));
        assert_eq!(tl.len(), 2);
        assert_eq!(tl.sample(1.0)["a/j"], 9.0);
        assert_eq!(tl.duration(), 2.0);
    }

    #[test]
    fn sampling_interpolates_between_keyframes() {
        let mut tl = Timeline::new();
        tl.add(0.0, values(&[("a/j", 0.0)]));
        tl.add(2.0, values(&[("a/j", 2.0)]));
        assert_eq!(tl.sample(1.0)["a/j"], 1.0);
        assert_eq!(tl.sample(0.5)["a/j"], 0.5);
    }

    #[test]
    fn sampling_clamps_outside_the_range() {
        let mut tl = Timeline::new();
        tl.add(1.0, values(&[("a/j", 3.0)]));
        tl.add(2.0, values(&[("a/j", 5.0)]));
        assert_eq!(tl.sample(-10.0)["a/j"], 3.0);
        assert_eq!(tl.sample(99.0)["a/j"], 5.0);
    }

    #[test]
    fn a_joint_missing_on_one_side_holds_its_value() {
        let mut tl = Timeline::new();
        tl.add(0.0, values(&[("a/j", 1.0), ("a/k", 7.0)]));
        tl.add(2.0, values(&[("a/j", 3.0)]));
        let mid = tl.sample(1.0);
        assert_eq!(mid["a/j"], 2.0);
        assert_eq!(mid["a/k"], 7.0, "absent joint holds instead of drifting to 0");
    }

    #[test]
    fn empty_timeline_samples_empty() {
        assert!(Timeline::new().sample(1.0).is_empty());
        assert_eq!(Timeline::new().duration(), 0.0);
    }

    #[test]
    fn remove_reports_whether_a_keyframe_existed() {
        let mut tl = Timeline::new();
        tl.add(1.5, values(&[("a/j", 1.0)]));
        assert!(tl.remove(1.5));
        assert!(!tl.remove(1.5));
        assert!(tl.is_empty());
    }

    #[test]
    fn negative_times_clamp_to_zero() {
        let mut tl = Timeline::new();
        tl.add(-3.0, values(&[("a/j", 1.0)]));
        assert_eq!(tl.times(), vec![0.0]);
    }

    #[test]
    fn timeline_round_trips_through_json() {
        let mut tl = Timeline::new();
        tl.add(0.0, values(&[("arm/j1", 0.0)]));
        tl.add(1.25, values(&[("arm/j1", 1.57)]));
        let json = serde_json::to_string(&tl).unwrap();
        let back: Timeline = serde_json::from_str(&json).unwrap();
        assert_eq!(tl, back);
    }
}
