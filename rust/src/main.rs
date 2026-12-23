use fix_my_words_poc::{app, log};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    log::hide_panic_messages();
    app::run()
}
