fn main() {
    println!("cargo:rerun-if-changed=src/window.cpp");
    let qt = pkg_config::Config::new()
        .cargo_metadata(false)
        .atleast_version("6.8")
        .probe("Qt6WebEngineWidgets")
        .unwrap();
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .includes(qt.include_paths)
        .file("src/window.cpp")
        .compile("window");
    pkg_config::probe_library("Qt6WebEngineWidgets").unwrap();
}
