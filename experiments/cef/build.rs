fn main() {
    println!("cargo:rustc-link-search=native=/usr/lib/cef");
    println!("cargo:rustc-link-lib=cef");
}
