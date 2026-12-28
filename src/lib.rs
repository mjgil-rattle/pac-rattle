//! PAC Rattle library surface.
//!
//! PAC Rattle pairs deterministic geometry audits (topology, manifoldness, physical
//! measurement) with PAC-style statistical contracts (cross-view projection
//! consistency, pose deformability, conformal aesthetic bounds, Bradley-Terry
//! preference) and emits a signed `.pratt` certificate for the audited asset.
//!
//! The crate ships two binaries:
//! * `pac-rattle` — the reference verification demo (`src/main.rs`).
//! * `pac-rattle-verify` — the Phase 5 command line tool (`src/bin/pac-rattle-verify.rs`).

pub mod appeal;
pub mod core_stats;
pub mod crypto_cert;
mod fast_hash;
pub mod generate;
pub mod geom_mesh;
pub mod gltf;
mod gltf_notes;
pub mod import;
pub mod minimal;
pub mod orchestrator;
pub mod projection;
pub mod proofs;
pub mod report;
pub mod rigging;
pub mod spec;
