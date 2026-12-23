//! What a saved file holds. `store` reads and writes it.

/// What a file's text gave. The value can always be used.
pub enum Parsed<T> {
    Good(T),
    /// The usable parts, with `unread()` for the rest.
    Damaged(T),
    /// Written by a newer build: what this one understands.
    Newer(T),
}

/// `default()` is what "no file" gives.
pub trait Document: Clone + Default {
    /// Such as "settings.json".
    const FILE: &'static str;
    /// Such as "settings", for the message.
    const WHAT: &'static str;
    /// What a file gives when it is there but cannot be read.
    fn unread() -> Self {
        Self::default()
    }
    /// A second sentence for the message.
    fn note(&self) -> Option<&'static str> {
        None
    }
    fn parse(text: &str) -> Parsed<Self>;
    fn text(&self) -> String;
}
