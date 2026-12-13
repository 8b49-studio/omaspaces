fn main() {
    let path = "/usr/include/cef/include/cef_version.h";
    println!("cargo:rerun-if-changed={path}");
    let header = std::fs::read_to_string(path).expect("install the Arch cef package");
    assert!(
        header.contains("#define CEF_VERSION \"158.0.7+"),
        "expected cef 158.0.7"
    );
    println!("cargo:rustc-link-arg-bin=omaspaces-cef=-Wl,-rpath,/usr/lib/cef");
}
