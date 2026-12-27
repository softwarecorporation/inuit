fn main() {
    // Enable the production grapheme callbacks only in this benchmark crate.
    // inuit-inaug itself stays off so the Rust reference cannot call edit.in.
    println!("cargo:rustc-check-cfg=cfg(inauguration_edit)");
    println!("cargo:rustc-cfg=inauguration_edit");
    println!("cargo:rerun-if-env-changed=BENCH_NATIVE");
    let dir = std::env::var("BENCH_NATIVE").expect("build with run.sh");
    for file in [
        "bench.o",
        "libedit.a",
        "libdata.a",
        "libsprings.a",
        "libmask.a",
        "libdiscover.a",
        "libpaint.a",
        "liblayout.a",
        "libreflow.a",
    ] {
        println!("cargo:rerun-if-changed={dir}/{file}");
        println!("cargo:rustc-link-arg-bin=bench-languages={dir}/{file}");
    }
}
