fn main() {
    println!("cargo:rerun-if-changed=schemas/meerkat.capnp");
    capnpc::CompilerCommand::new()
        .src_prefix("schemas")
        .file("schemas/meerkat.capnp")
        .run()
        .expect("compiling schemas/meerkat.capnp with capnpc");
}
