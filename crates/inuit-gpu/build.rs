fn main() {
    println!("cargo:rustc-check-cfg=cfg(inuit_gles_test)");
    println!("cargo:rerun-if-changed=src/paint.comp");
    #[cfg(feature = "vulkan")]
    compile();
    println!("cargo:rustc-check-cfg=cfg(inuit_metallib)");
    println!("cargo:rerun-if-changed=src/paint.metal");
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    let sdk = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => "macosx",
        Ok("ios") => match std::env::var("CARGO_CFG_TARGET_ABI").as_deref() {
            Ok("macabi") => "macosx",
            Ok("sim") => "iphonesimulator",
            _ => "iphoneos",
        },
        _ => return,
    };
    if compile_metal(sdk) {
        println!("cargo:rustc-cfg=inuit_metallib");
    }
}

// The optional Metal toolchain need not be installed to build an Apple app.
fn compile_metal(sdk: &str) -> bool {
    use std::{env, path::PathBuf, process::Command};
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let air = out.join("paint.air");
    let library = out.join("paint.metallib");
    Command::new("xcrun")
        // The version of the language of Metal is named, so that the library
        // does not follow the default of the compiler that builds it. Xcode
        // 27.3 chooses 4.1, which the system of iOS refuses to load; 3.1 is the
        // lowest version that compiler can write.
        .args(["--sdk", sdk, "metal", "-c", "-std=metal3.1", "src/paint.metal", "-o"])
        .arg(&air)
        .status()
        .is_ok_and(|status| status.success())
        && Command::new("xcrun")
            .args(["--sdk", sdk, "metallib"])
            .arg(air)
            .arg("-o")
            .arg(library)
            .status()
            .is_ok_and(|status| status.success())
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
    let mut words = spv::write_vec(&module, &info, &options, None).unwrap();
    // Naga 24 lacks GLSL `precise`. Decorate the SPIR-V arithmetic at build
    // time so a fused multiply-add cannot move a mapped texel boundary.
    const OP_DECORATE: u32 = 71;
    const NO_CONTRACTION: u32 = 42;
    let mut annotations = None;
    let mut decorations = Vec::new();
    let mut at = 5; // Skip the SPIR-V header.
    while at < words.len() {
        match words[at] & 0xffff {
            OP_DECORATE => { annotations.get_or_insert(at); }
            129 | 133 | 142 => { // OpFAdd, OpFMul, OpVectorTimesScalar
                decorations.extend([(3 << 16) | OP_DECORATE, words[at + 2], NO_CONTRACTION]);
            }
            _ => {}
        }
        at += (words[at] >> 16) as usize;
    }
    let at = annotations.expect("paint shader has a descriptor binding");
    words.splice(at..at, decorations);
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
