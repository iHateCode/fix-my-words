#[path = "build_version.rs"]
mod build_version;

fn main() {
    version();
    // tests/settings_window.rs finds buttons by their labels, which needs Slint's debug information.
    let debug = std::env::var("PROFILE").is_ok_and(|profile| profile == "debug");
    let config = slint_build::CompilerConfiguration::new().with_debug_info(debug);
    // ui/app.slint only brings the screens together: Slint compiles one file per program.
    slint_build::compile_with_config("ui/app.slint", config)
        .expect("the .slint files must compile");
    exe_icon();
}

/// Sets `FMW_VERSION` and `FMW_BUILD_NUMBER`, and says when to read them again.
fn version() {
    let here = std::path::Path::new(".");
    // What goes into the app.
    let sources = [
        "assets",
        "build.rs",
        "build_version.rs",
        "Cargo.lock",
        "Cargo.toml",
        "patches",
        "src",
        "ui",
        "../shared",
    ];
    let (version, number) = build_version::read(here, env!("CARGO_PKG_VERSION"), &sources);
    println!("cargo:rustc-env=FMW_VERSION={version}");
    println!("cargo:rustc-env=FMW_BUILD_NUMBER={number}");
    // A commit or a switch of branch, and a change to the sources.
    let git = |name: &str| build_version::git(here, &["rev-parse", "--git-path", name]);
    let branch = build_version::git(here, &["symbolic-ref", "-q", "HEAD"]);
    let inside = [
        "HEAD",
        "index",
        "packed-refs",
        branch.as_deref().unwrap_or("HEAD"),
    ]
    .into_iter()
    .filter_map(git);
    for path in inside.chain(sources.map(String::from)) {
        // A path that is not there would make every build read the version again.
        if std::path::Path::new(&path).exists() {
            println!("cargo:rerun-if-changed={path}");
        }
    }
}

/// Puts `assets/FixMyWords.ico` into the Windows `.exe`. The Microsoft linker takes a compiled resource
/// file as it is, and that format is simple enough to write here, so no resource compiler is needed.
fn exe_icon() {
    println!("cargo:rerun-if-changed=assets/FixMyWords.ico");
    let target = |name| std::env::var(name).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") != "windows" || target("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let ico = std::fs::read("assets/FixMyWords.ico").expect("the icon must be readable");
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    // The file starts with an empty entry. The icon's directory is the `.ico`'s own, with each frame's
    // place in the file replaced by its number.
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]);
    let mut group = ico[..6].to_vec();
    for number in 1..=count {
        let entry = &ico[6 + usize::from(number - 1) * 16..][..16];
        let at = |i: usize| u32::from_le_bytes(entry[i..i + 4].try_into().unwrap()) as usize;
        resource(&mut res, 3, number, &ico[at(12)..][..at(8)]); // 3 is RT_ICON
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&number.to_le_bytes());
    }
    resource(&mut res, 14, 1, &group); // 14 is RT_GROUP_ICON
    let path = std::path::PathBuf::from(target("OUT_DIR")).join("icon.res");
    std::fs::write(&path, res).expect("the resource file must be written");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}

/// One entry of a `.res` file, with a numbered type and name.
fn resource(res: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    res.extend_from_slice(&(data.len() as u32).to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes()); // the length of this header
    for half in [0xFFFF, kind, 0xFFFF, name] {
        res.extend_from_slice(&u16::to_le_bytes(half));
    }
    let (flags, language): (u16, u16) = if kind == 0 { (0, 0) } else { (0x1030, 0x0409) };
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&flags.to_le_bytes());
    res.extend_from_slice(&language.to_le_bytes());
    res.extend_from_slice(&[0; 8]);
    res.extend_from_slice(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
