//! The keyboard rule of the open panel.

use std::sync::atomic::{AtomicBool, Ordering};

/// Whether the open panel has had the keyboard, without a break, since it opened.
#[derive(Default)]
pub struct KeptKeyboard {
    kept: AtomicBool,
}

impl KeptKeyboard {
    /// A closed panel opens.
    pub fn opened(&self, with_keyboard: bool) {
        self.kept.store(with_keyboard, Ordering::SeqCst);
    }

    /// The system says the panel lost the keyboard.
    pub fn lost(&self) {
        self.kept.store(false, Ordering::SeqCst);
    }

    pub fn closed(&self) {
        self.kept.store(false, Ordering::SeqCst);
    }

    /// `has_it_now`: what the system says at this moment. Both must be true.
    pub fn kept(&self, has_it_now: bool) -> bool {
        self.kept.load(Ordering::SeqCst) && has_it_now
    }
}
