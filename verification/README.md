# Codimate formal verification

Run with Kani 0.68.0:

```sh
cargo install --locked kani-verifier --version 0.68.0
cargo kani setup
kani verification/timeline.rs --output-format terse
cargo test -p codimate-reconcile -p codimate-core -p codimate-animation --locked
```

The standalone harness imports the same timeline arithmetic used by
`Explanation::resolve` and the constructor; it does not duplicate it.

- `segment_end_is_valid_or_rejected`: for arbitrary IEEE-754 f32 inputs, an
  accepted positive segment has finite, strictly increasing endpoints, and
  a finite positive duration starting at zero is accepted.
- `two_segment_seek_is_independent`: for every finite f32 normalized seek
  input and intervening seek input, on two one-second segments, the active
  segment and its local clock match the expected partition and are repeatable.
  The harness unwinds the two-segment loop and checks its unwinding assertion.
- `three_segments_partition_the_timeline`: for three segments of duration
  independently chosen as one or two seconds and every finite f32 seek input,
  sampling selects a containing interval (or the exact final endpoint) and
  returns a bounded local time.

The concrete-scene regression test exercises real reconciliation and seek
order, rather than asserting that timeline dispatch alone proves rendering.
The draw-order rule is destination layer for surviving/entering shapes and
source layer for exiting shapes. A duplicate identity in either input to
`build_segment` is rejected. Zero-duration events can still advance the
authored scene without adding a time interval.

Not yet proven: arbitrary-length timelines, absolute floating-point timing
accuracy, all scene and motion implementations, user-supplied closure purity,
or pixel-level rendering equality. Public `Explanation` fields can bypass
constructor validation. The interpolation code is not covered.
