//! Decides whether requests go to OpenRouter or a local test server.

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Server {
    OpenRouter,
    Test(reqwest::Url),
}

pub const OVERRIDE_ALLOWED: bool = cfg!(debug_assertions);
pub const STUB_KEY: &str = "sk-or-stub";
pub const ENV_VAR: &str = "FMW_POC_OPENROUTER_BASE_URL";

/// Accepts only `http` URLs to `localhost` or `127.0.0.1` without credentials, and only when
/// `override_allowed` is true. Every other input resolves to `Server::OpenRouter`.
pub fn server(value: Option<&str>, override_allowed: bool) -> Server {
    if !override_allowed {
        return Server::OpenRouter;
    }
    let Some(raw) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        return Server::OpenRouter;
    };
    let Ok(url) = reqwest::Url::parse(raw) else {
        return Server::OpenRouter;
    };
    if url.scheme() != "http" {
        return Server::OpenRouter;
    }
    if !matches!(url.host_str(), Some("localhost" | "127.0.0.1")) {
        return Server::OpenRouter;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Server::OpenRouter;
    }
    Server::Test(url)
}
