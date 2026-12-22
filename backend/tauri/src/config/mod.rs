mod lucky_core;
mod core;
mod draft;
pub mod lucky;
mod prfitem;
mod profiles;
mod runtime;

pub use self::{lucky_core::*, core::*, draft::*, prfitem::*, profiles::*, runtime::*};

pub use self::lucky::IVerge;


pub fn patch_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: once_cell::sync::OnceCell<tokio::sync::Mutex<()>> =
        once_cell::sync::OnceCell::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}
