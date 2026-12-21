//! Pure timeline arithmetic, shared by the engine and the Kani harnesses.

/// A positive segment must advance the representable timeline without overflow.
pub(crate) fn checked_end(start: f32, duration: f32) -> Option<f32> {
    if !start.is_finite() || start < 0.0 || !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    let end = start + duration;
    (end.is_finite() && end > start).then_some(end)
}

/// Sample a validated timeline. Boundaries belong to the next segment, while
/// the final endpoint belongs to the last segment at local time 1.
pub(crate) fn sample<T>(segments: &[(f32, f32, T)], total: f32, t: f32) -> Option<(&T, f32)> {
    let seconds = t.clamp(0.0, 1.0) * total;
    for (start, duration, payload) in segments {
        if seconds < start + duration {
            return Some((payload, ((seconds - start) / duration).clamp(0.0, 1.0)));
        }
    }
    segments.last().map(|(_, _, payload)| (payload, 1.0))
}
