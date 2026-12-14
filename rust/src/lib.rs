//! Zero-telemetry public adoption statistics, `tokei` codebase analytics,
//! Cap'n Proto wire snapshots, scoped portfolio rollups, and multi-language
//! runtime citation codegen.

pub mod meerkat_capnp {
    include!(concat!(env!("OUT_DIR"), "/meerkat_capnp.rs"));
}

pub mod cite_codegen;
pub mod codebase;
pub mod collectors;
pub mod config;
pub mod fetch;
pub mod http;
pub mod model;
pub mod render;
pub mod rollup;
pub mod svg;
pub mod wire;
