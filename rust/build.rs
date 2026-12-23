fn main() {
    // tests/settings_window.rs finds buttons by their labels, which needs Slint's debug information.
    let debug = std::env::var("PROFILE").is_ok_and(|profile| profile == "debug");
    let config = slint_build::CompilerConfiguration::new().with_debug_info(debug);
    // ui/app.slint only brings the screens together: Slint compiles one file per program.
    slint_build::compile_with_config("ui/app.slint", config)
        .expect("the .slint files must compile");
}
