fn main() {
    println!("cargo:rerun-if-env-changed=BENCH_NATIVE");
    let dir = std::env::var("BENCH_NATIVE").expect("build with run.sh");
    for file in [
        "bench.o",
        "libedit.a",
        "libdata.a",
        "libsprings.a",
        "libpaint.a",
        "liblayout.a",
    ] {
        println!("cargo:rerun-if-changed={dir}/{file}");
        println!("cargo:rustc-link-arg-bin=bench-languages={dir}/{file}");
    }
}
