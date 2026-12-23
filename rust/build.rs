fn main() {
    // ui/app.slint only brings the screens together: Slint compiles one file per program.
    slint_build::compile("ui/app.slint").expect("the .slint files must compile");
}
