fn main() {
    println!("cargo:rerun-if-changed=src/paint.comp");
    #[cfg(feature = "vulkan")]
    compile();
}

#[cfg(feature = "vulkan")]
fn compile() {
    use naga::{back::spv, front::glsl, valid};
    let source = include_str!("src/paint.comp");
    let module = glsl::Frontend::default()
        .parse(&glsl::Options::from(naga::ShaderStage::Compute), source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    let info = valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    // MoltenVK can give the GLSL helper and its entry wrapper the same MSL
    // name when SPIR-V carries debug names. Emit identical code in both builds.
    let mut options = spv::Options::default();
    options.flags.remove(spv::WriterFlags::DEBUG);
    let words = spv::write_vec(&module, &info, &options, None).unwrap();
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("paint.spv");
    std::fs::write(
        path,
        words
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>(),
    )
    .unwrap();
}
