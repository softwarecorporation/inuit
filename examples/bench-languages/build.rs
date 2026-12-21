fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    for file in [
        "bench.o",
        "target/libedit.a",
        "target/libdata.a",
        "target/libsprings.a",
    ] {
        println!("cargo:rerun-if-changed={file}");
        println!("cargo:rustc-link-arg-bin=bench-languages={dir}/{file}");
    }
}
