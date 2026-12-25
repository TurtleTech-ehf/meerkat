//! TurtleTech-ehf/meerkat — Native Rust adoption statistics, Cap'n Proto wire
//! snapshots, `tokei` codebase analytics, CHAOSS sustainability, FAIR4RS checks,
//! standards metadata export, scoped rollups, and runtime citation codegen.

#[allow(clippy::all, dead_code, unused_parens, missing_docs)]
pub mod meerkat_capnp {
    include!(concat!(env!("OUT_DIR"), "/meerkat_capnp.rs"));
}

pub mod cite_codegen;
pub mod codebase;
pub mod collectors;
pub mod config;
pub mod contributions;
pub mod coverage;
pub mod cv;
pub mod fetch;
pub mod http;
mod markup;
pub mod model;
mod paths;
pub mod render;
pub mod rollup;
pub mod sbom;
pub mod standards;
pub mod sustainability;
pub mod svg;
pub mod wire;
