use std::env;

fn main() {
    let dir = env::var("CARGO_MANIFEST_DIR").unwrap();

    // `-T<script>` tells the linker to use kernel/kernel.ld rather than default
    println!("cargo:rustc-link-arg=-T{dir}/kernel.ld");
    
    println!("cargo:rerun-if-changed={dir}/kernel.ld");
}
