//! Turning a character's outlines about its joints.
//!
//! An outline hangs from a chain of joints, and every point of it goes
//! through the same turns. So the chain is worked out once for each moment,
//! not once for each point.

use codimate_core::Vec2;

/// A turn about a point.
pub(crate) struct Turn {
    pivot: Vec2,
    sin: f32,
    cos: f32,
}

impl Turn {
    pub(crate) fn new(pivot: Vec2, degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self { pivot, sin, cos }
    }

    pub(crate) fn apply(&self, point: Vec2) -> Vec2 {
        let Self { pivot, sin, cos } = *self;
        let (x, y) = (point.x - pivot.x, point.y - pivot.y);
        Vec2::new(pivot.x + x * cos - y * sin, pivot.y + x * sin + y * cos)
    }
}

/// The turns of a chain of joints, the one nearest the root first. `angle` is
/// a joint's own, in degrees. A joint is carried by those before it.
pub(crate) fn chain(joints: &[(String, Vec2)], angle: impl Fn(&str) -> f32) -> Vec<Turn> {
    let mut turns = Vec::with_capacity(joints.len());
    for (name, pivot) in joints {
        let turn = Turn::new(through(&turns, *pivot), angle(name));
        turns.push(turn);
    }
    turns
}

/// Where a point ends after all the turns.
pub(crate) fn through(turns: &[Turn], point: Vec2) -> Vec2 {
    turns.iter().fold(point, |point, turn| turn.apply(point))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_joint_rotation_carries_a_child_before_its_own_turn() {
        let joints = [
            ("body".into(), Vec2::new(0.0, 0.0)),
            ("arm".into(), Vec2::new(2.0, 0.0)),
        ];
        let point = through(&chain(&joints, |_| 90.0), Vec2::new(3.0, 0.0));
        assert!((point.x + 1.0).abs() < 1e-5, "{point:?}");
        assert!((point.y - 2.0).abs() < 1e-5, "{point:?}");
    }

    /// The definition: each joint's place is that of a point turned by the
    /// joints before it. It works the whole chain out again for every point.
    fn one_by_one(point: Vec2, joints: &[(String, Vec2)], angles: &[f32]) -> Vec2 {
        (0..joints.len()).fold(point, |point, i| {
            let pivot = one_by_one(joints[i].1, &joints[..i], angles);
            Turn::new(pivot, angles[i]).apply(point)
        })
    }

    #[test]
    fn a_chain_worked_out_once_is_the_same_to_the_last_bit() {
        for i in 0..2000 {
            let number = |k: i32| ((i * 37 + k * 101) as f32 * 0.7131).sin();
            let joints: Vec<_> = (0..i % 6)
                .map(|k| (k.to_string(), Vec2::new(number(k), number(k + 10))))
                .collect();
            let angles: Vec<f32> = (0..6).map(|k| number(k + 20) * 200.0).collect();
            let turns = chain(&joints, |name| angles[name.parse::<usize>().unwrap()]);
            let point = Vec2::new(number(30), number(31));
            let (a, b) = (through(&turns, point), one_by_one(point, &joints, &angles));
            assert_eq!(
                (a.x.to_bits(), a.y.to_bits()),
                (b.x.to_bits(), b.y.to_bits())
            );
        }
    }
}
