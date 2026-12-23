//! Runs the real Mac code for test/mac/driver.swift: the app's clipboard rules, text boxes and panel.
//! Commands on standard input: `target`, `read`, `paste <text>`, `show`, `show-quietly`, `hide`, `ordinary`,
//! `state` and `quit`. Each answers with one line. It prints the text it reads, so use it only on test documents.

#[cfg(target_os = "macos")]
slint::slint! {
    #[edition = "1.19"]
    export component Panel inherits Window {
        callback key(string);
        public function take-keys() { keys.focus(); }
        title: "Text access test";
        no-frame: true;
        always-on-top: true;
        background: #20242c;
        keys := FocusScope {
            key-pressed(event) => { root.key(event.text); accept }
            Text { text: "Text access test"; color: white; }
        }
    }
    export component Ordinary inherits Window {
        title: "Ordinary window";
        Text { text: "Ordinary window"; }
    }
}

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use fix_my_words_poc::platform::{self, Desktop};
    use fix_my_words_poc::text_flow::{paste, read_selection};
    use fix_my_words_poc::types::{ReadResult, Rect, Target};
    use slint::ComponentHandle;
    use slint::platform::Key;

    /// The kind of each visible window of this program, in name order.
    fn window_kinds() -> String {
        let main_thread = objc2::MainThreadMarker::new().expect("the window thread");
        let windows = objc2_app_kit::NSApplication::sharedApplication(main_thread).windows();
        let mut kinds: Vec<_> = windows
            .iter()
            .filter(|window| window.isVisible())
            .map(|window| window.class().name().to_string_lossy().into_owned())
            .collect();
        kinds.sort();
        kinds.join(",")
    }

    fn on_worker(desktop: &dyn Desktop, target: &mut Target, line: &str) {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("target", _) => {
                let found = desktop.front_target();
                *target = found.unwrap_or(Target(0));
                let (access, anchor) = (desktop.access(*target), desktop.anchor(*target));
                let area = slint::invoke_from_event_loop(move || {
                    println!("area {:?}", platform::visible_area(anchor));
                });
                let found = found.is_some() && area.is_ok();
                println!("target found={found} access={access:?} anchor={anchor:?}");
            }
            ("read", _) => {
                let direct = matches!(
                    desktop.read_direct(*target),
                    fix_my_words_poc::types::DirectRead::Text(_)
                );
                let read = read_selection(desktop, *target);
                let result = match read.result {
                    ReadResult::Text(text) => format!("text={text}"),
                    ReadResult::NothingSelected { .. } => "nothing-selected".into(),
                    ReadResult::NoAccess(access) => format!("no-access={access:?}"),
                    ReadResult::ClipboardUnsafe => "clipboard-unsafe".into(),
                };
                let back = read.clipboard_back;
                println!("read direct={direct} back={back} {result}");
            }
            ("paste", text) => println!("paste {:?}", paste(desktop, *target, text)),
            _ => println!("error unknown command"),
        }
    }

    platform::init_backend()?;
    let panel = platform::as_panel(Panel::new)?;
    let ordinary = Ordinary::new()?;
    let weak = panel.as_weak();
    panel.on_key(move |text| {
        if text == slint::SharedString::from(Key::Escape) {
            println!("key Esc");
            if let Some(panel) = weak.upgrade() {
                let _ = platform::hide_panel(panel.window());
            }
        } else {
            println!("key {text}");
        }
    });

    let (weak, weak_ordinary) = (panel.as_weak(), ordinary.as_weak());
    std::thread::spawn(move || {
        let desktop = platform::desktop();
        let mut target = Target(0);
        for line in std::io::stdin().lines().map_while(Result::ok) {
            let show = |take_keyboard| {
                weak.upgrade_in_event_loop(move |panel| {
                    let at = Rect {
                        x: 640,
                        y: 120,
                        width: 300,
                        height: 100,
                    };
                    let shown = platform::show_panel(panel.window(), at, take_keyboard);
                    panel.invoke_take_keys();
                    println!("shown ok={}", shown.is_ok());
                })
            };
            let sent = match line.as_str() {
                "show" => show(true),
                "show-quietly" => show(false),
                "hide" => weak.upgrade_in_event_loop(|panel| {
                    println!("hidden ok={}", platform::hide_panel(panel.window()).is_ok());
                }),
                "ordinary" => weak_ordinary.upgrade_in_event_loop(|window| {
                    let shown = window.show().is_ok();
                    println!("ordinary ok={shown} windows={}", window_kinds());
                }),
                "state" => weak.upgrade_in_event_loop(|panel| {
                    let window = panel.window();
                    let (keyboard, visible) = (platform::has_keyboard(window), window.is_visible());
                    println!("state keyboard={keyboard} visible={visible}");
                }),
                "quit" => {
                    let _ = slint::quit_event_loop();
                    return;
                }
                line => {
                    on_worker(&*desktop, &mut target, line);
                    Ok(())
                }
            };
            if sent.is_err() {
                return;
            }
        }
    });

    println!("ready");
    slint::run_event_loop_until_quit()?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {}
