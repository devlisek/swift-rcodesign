//! The Rust libraries used by xtool, behind one C ABI.
//!
//! Everything ships in a single static library because each Rust staticlib
//! embeds its own copy of the standard library, so linking two of them into one
//! binary can fail with duplicate symbols. Linkers with dead stripping enabled
//! drop the modules that a binary doesn't call.

mod codesign;
mod ffi;
mod raster;
