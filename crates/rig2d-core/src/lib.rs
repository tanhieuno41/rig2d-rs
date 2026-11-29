//! rig2d-core — 2D skeletal animation engine.
//!
//! The project model *is* the documented Spine JSON skeleton document (skeleton /
//! bones / slots / ik / transform / path / skins / events / animations), typed with
//! serde so import and export are the same structs. Everything here is pure: no
//! filesystem, no clock, no GUI, which keeps it testable and lets the same engine
//! back the editor, a headless exporter and the differential test suite.
#![forbid(unsafe_code)]

pub mod color;
pub mod curve;
pub mod io;
pub mod keys;
pub mod model;
pub mod ops;
pub mod runtime;
pub mod skel;

pub use color::{format_color, parse_color};
pub use model::{Project, SPINE_VERSION};
pub use runtime::{AttachmentGeometry, Skeleton};
