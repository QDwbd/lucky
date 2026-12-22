use std::io::Result;

use once_cell::sync::OnceCell;

#[path = "windows.rs"]
mod platform_impl;

static ID: OnceCell<String> = OnceCell::new();


pub fn register<F: FnMut(String) + Send + 'static>(scheme: &str, handler: F) -> Result<()> {
    platform_impl::register(scheme, handler)
}


pub fn prepare(identifier: &str) {
    platform_impl::prepare(identifier)
}
