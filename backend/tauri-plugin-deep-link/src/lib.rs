use std::io::Result;

use once_cell::sync::OnceCell;

#[path = "windows.rs"]
mod platform_impl;

static ID: OnceCell<String> = OnceCell::new();

// Consider adding a function to register without starting the listener.

/// Registers a handler for the given scheme.
///
pub fn register<F: FnMut(String) + Send + 'static>(scheme: &str, handler: F) -> Result<()> {
    platform_impl::register(scheme, handler)
}

/// Checks if current instance is the primary instance.
/// Also sends the URL event data to the primary instance and stops the process afterwards.
///
pub fn prepare(identifier: &str) {
    platform_impl::prepare(identifier)
}
