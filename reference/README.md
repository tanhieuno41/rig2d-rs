# reference/rig2d-js

The JavaScript editor this project was rebuilt from, kept here so the repository is
self-contained.

`tools/golden.mjs` runs it to produce `testdata/golden.json`, and `tests/golden.rs`
then checks that the Rust engine reproduces every number in that file. Without this
copy the differential test cannot be regenerated after a clean clone, because the
generator would reach outside the repository for its imports.

It is a fixture, not a dependency: nothing in `crates/` imports it, and the Rust
build does not read it.

## What was changed here

The engine in this folder is the reference the Rust port is measured against, so the
two must agree on the format's semantics. The following were corrected against the
official runtimes and are what the Rust side mirrors:

* A key that omits a channel means that channel's default there — every key takes
  part in interpolation.
* `rotate` reads both spellings: 4.1+ writes `value`, 3.8 wrote `angle`.
* Curve handles live in absolute time/value space (`CurveTimeline.setBezier`), and
  the value is read back from nine flattened samples.
* 3.8 wrote one run of four normalised handles shared by all channels; 4.2 writes
  absolute coordinates, one run per channel.
* `compress` and `stretch` on an IK constraint are booleans and are never
  interpolated; `softness` reads the second curve channel.
* IK and transform constraints are ported from `IkConstraint.apply` and
  `TransformConstraint.update`, including `updateAppliedTransform`.
* Curve keys missing a `nodes` list fall back to the skeleton's bone order.

Run it with `node reference/rig2d-js/src/...` or open `index.html` — but for this
repository the only supported use is through `tools/golden.mjs`.
