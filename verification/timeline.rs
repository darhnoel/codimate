//! Standalone Kani harnesses for the production timeline arithmetic.
//! Run from the repository root: kani verification/timeline.rs
#[path = "../crates/codimate-reconcile/src/timeline.rs"]
mod timeline;

use timeline::{checked_end, sample};

#[kani::proof]
fn segment_end_is_valid_or_rejected() {
    let start: f32 = kani::any();
    let duration: f32 = kani::any();
    if let Some(end) = checked_end(start, duration) {
        assert!(start.is_finite() && start >= 0.0);
        assert!(duration.is_finite() && duration > 0.0);
        assert!(end.is_finite() && end > start);
        assert_eq!(end, start + duration);
    }
    if start == 0.0 && duration.is_finite() && duration > 0.0 {
        assert_eq!(checked_end(start, duration), Some(duration));
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn two_segment_seek_is_independent() {
    let t: f32 = kani::any();
    let intervening: f32 = kani::any();
    kani::assume(t.is_finite());
    kani::assume(intervening.is_finite());
    let segments = [(0.0, 1.0, 0_u8), (1.0, 1.0, 1_u8)];
    let (id, local) = sample(&segments, 2.0, t).unwrap();
    assert!((0.0..=1.0).contains(&local));
    let normalized = t.clamp(0.0, 1.0);
    if normalized < 0.5 {
        assert_eq!(*id, 0);
        assert_eq!(local, 2.0 * normalized);
    } else {
        assert_eq!(*id, 1);
        assert_eq!(local, 2.0 * normalized - 1.0);
    }
    let _ = sample(&segments, 2.0, intervening);
    assert_eq!(sample(&segments, 2.0, t), Some((id, local)));
}

#[kani::proof]
#[kani::unwind(4)]
fn three_segments_partition_the_timeline() {
    // Eight duration combinations, with every finite f32 seek position.
    let a = if kani::any() { 1.0 } else { 2.0 };
    let b = if kani::any() { 1.0 } else { 2.0 };
    let c = if kani::any() { 1.0 } else { 2.0 };
    let total = a + b + c;
    let segments = [(0.0, a, 0_usize), (a, b, 1), (a + b, c, 2)];
    let t: f32 = kani::any();
    kani::assume(t.is_finite());
    let (id, local) = sample(&segments, total, t).unwrap();
    assert!(*id < segments.len());
    assert!((0.0..=1.0).contains(&local));
    let seconds = t.clamp(0.0, 1.0) * total;
    if seconds >= total {
        assert_eq!((*id, local), (2, 1.0));
    } else {
        let (start, duration, _) = segments[*id];
        assert!(start <= seconds && seconds < start + duration);
    }
}
