#[path = "../inuit-inaug/compiler.rs"]
mod compiler;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(inuit_gles_test)");
    println!("cargo:rustc-check-cfg=cfg(inuit_gles)");
    if cfg!(feature = "gles") && std::env::var("TARGET").unwrap() == "x86_64-unknown-linux-gnu" {
        println!("cargo:rerun-if-changed=src/gles.in");
        let (mode, compiler) = compiler::discover(true);
        let result = compiler.ok_or("compiler not found").and_then(compile_gles);
        if let Err(reason) = result {
            assert!(mode != "required", "INUIT_INAUGURATION=required: GLES unavailable: {reason}");
            if mode != "off" {
                println!("cargo:warning=GLES unavailable: {reason}; keeping Vulkan and software");
            }
        }
    }
    println!("cargo:rerun-if-changed=src/paint.comp");
    #[cfg(feature = "vulkan")]
    compile();
    println!("cargo:rustc-check-cfg=cfg(inuit_metallib)");
    println!("cargo:rerun-if-changed=src/paint.metal");
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    // Without an explicit target Metal can use the SDK version, or even
    // produce an iPhone library for Catalyst. Default to the Metal 3.0 floors.
    let (sdk, os, suffix, variable, floor) = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => ("macosx", "macosx", "", "MACOSX_DEPLOYMENT_TARGET", "13.0"),
        Ok("ios") => {
            let (sdk, suffix) = match std::env::var("CARGO_CFG_TARGET_ABI").as_deref() {
                Ok("macabi") => ("macosx", "-macabi"),
                Ok("sim") => ("iphonesimulator", "-simulator"),
                _ => ("iphoneos", ""),
            };
            (sdk, "ios", suffix, "IPHONEOS_DEPLOYMENT_TARGET", "16.0")
        }
        _ => return,
    };
    println!("cargo:rerun-if-env-changed={variable}");
    let min = std::env::var(variable).unwrap_or_default();
    let min = if min.is_empty() { floor } else { &min };
    let target = format!("air64-apple-{os}{min}{suffix}");
    if compile_metal(sdk, &target) {
        println!("cargo:rustc-cfg=inuit_metallib");
    }
}

fn compile_gles(compiler: std::path::PathBuf) -> Result<(), &'static str> {
    use std::{env, fs, path::PathBuf, process::Command};
    // Never reuse the compiler cache or an object from a previous compiler.
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("gles");
    if out.exists() {
        fs::remove_dir_all(&out).unwrap();
    }
    fs::create_dir(&out).unwrap();
    fs::copy("src/gles.in", out.join("gles.in")).unwrap();
    if !Command::new(compiler)
        .current_dir(&out)
        .args(["compile", "--target", "native", "--target-triple", "x86_64-unknown-linux-gnu",
            "--linkage", "static-lib", "--profile", "lean", "--path", "gles.in", "--out", "gles.o"])
        .status().is_ok_and(|s| s.success()) || !out.join("gles.o").is_file() {
        return Err("could not compile gles.in");
    }
    if !Command::new("ar").current_dir(&out).args(["crs", "libinuit_gles.a", "gles.o"])
        .status().is_ok_and(|s| s.success()) {
        return Err("could not archive gles.o");
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=inuit_gles");
    println!("cargo:rustc-link-lib=dylib:+verbatim=libEGL.so.1");
    println!("cargo:rustc-link-lib=dylib:+verbatim=libGLESv2.so.2");
    println!("cargo:rustc-cfg=inuit_gles");
    Ok(())
}

// The optional Metal toolchain need not be installed to build an Apple app.
fn compile_metal(sdk: &str, target: &str) -> bool {
    use std::{env, path::PathBuf, process::Command};
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let air = out.join("paint.air");
    let library = out.join("paint.metallib");
    Command::new("xcrun")
        // Metal 3.1 raises lower targets to iOS 17 and macOS 14.
        .args(["--sdk", sdk, "metal", "-c", "-std=metal3.0", "-target", target, "src/paint.metal", "-o"])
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
    // Naga 24 emits StorageBuffer + Block even for SPIR-V 1.0. Encode the
    // paint shader's single storage block as Uniform + BufferBlock instead,
    // so Vulkan 1.0 devices need no storage-class extension.
    const STORAGE_BUFFER: u32 = 12;
    const UNIFORM: u32 = 2;
    const BLOCK: u32 = 2;
    const BUFFER_BLOCK: u32 = 3;
    let mut blocks = std::collections::BTreeMap::new();
    let mut storage_blocks = 0;
    // Naga 24 lacks GLSL `precise`. Decorate the SPIR-V arithmetic at build
    // time so contraction cannot move a mapped texel or a triangle edge.
    const OP_DECORATE: u32 = 71;
    const NO_CONTRACTION: u32 = 42;
    let mut annotations = None;
    let mut decorations = Vec::new();
    let mut at = 5; // Skip the SPIR-V header.
    while at < words.len() {
        let len = (words[at] >> 16) as usize;
        match words[at] & 0xffff {
            10 => { // OpExtension
                let name = words[at + 1..at + len].iter().flat_map(|w| w.to_le_bytes());
                if name.take_while(|&b| b != 0).eq("SPV_KHR_storage_buffer_storage_class".bytes()) {
                    words.drain(at..at + len);
                    continue;
                }
            }
            32 if words[at + 2] == STORAGE_BUFFER => { // OpTypePointer
                words[at + 2] = UNIFORM;
                // Decorations precede types. Leave unrelated blocks alone.
                if let Some(index) = blocks.remove(&words[at + 3]) {
                    words[index] = BUFFER_BLOCK;
                    storage_blocks += 1;
                }
            }
            59 if words[at + 3] == STORAGE_BUFFER => words[at + 3] = UNIFORM, // OpVariable
            OP_DECORATE => {
                annotations.get_or_insert(at);
                if words[at + 2] == BLOCK {
                    blocks.insert(words[at + 1], at + 2);
                }
            }
            129 | 131 | 133 | 142 => { // OpFAdd, OpFSub, OpFMul, OpVectorTimesScalar
                decorations.extend([(3 << 16) | OP_DECORATE, words[at + 2], NO_CONTRACTION]);
            }
            _ => {}
        }
        at += len;
    }
    assert_eq!(storage_blocks, 1, "paint shader must have one storage block");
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
