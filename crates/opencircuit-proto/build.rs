fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto_root = std::path::PathBuf::from("../../proto");
    let protos = [
        proto_root.join("opencircuit/v1/circuit.proto"),
        proto_root.join("opencircuit/v1/simulation.proto"),
        proto_root.join("opencircuit/v1/render.proto"),
        proto_root.join("opencircuit/v1/service.proto"),
    ];

    for proto in &protos {
        println!("cargo:rerun-if-changed={}", proto.display());
    }

    let enable_grpc = std::env::var_os("CARGO_FEATURE_GRPC").is_some();

    tonic_build::configure()
        .build_server(enable_grpc)
        .build_client(enable_grpc)
        .compile_protos(&protos, &[proto_root])?;

    Ok(())
}
