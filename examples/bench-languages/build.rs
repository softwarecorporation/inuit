fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=bench.o");
    println!("cargo:rustc-link-arg={dir}/bench.o");
}
