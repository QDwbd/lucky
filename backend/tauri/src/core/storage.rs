use crate::utils::dirs;
use rocksdb::MultiThreaded;
use std::sync::{Arc, OnceLock};


pub struct Storage {
    instance: Option<rocksdb::TransactionDB<MultiThreaded>>,
}

impl Storage {
    pub fn global() -> &'static Self {
        static STORAGE: OnceLock<Arc<Storage>> = OnceLock::new();

        STORAGE.get_or_init(|| {

            let instance = dirs::storage_path().ok().and_then(|path| {
                match rocksdb::TransactionDB::<MultiThreaded>::open_default(&path) {
                    Ok(db) => Some(db),
                    Err(err) => {
                        log::error!(target: "app", "failed to open storage: {err}");
                        None
                    }
                }
            });
            Arc::new(Storage { instance })
        })
    }

    pub fn get_instance(&self) -> Option<&rocksdb::TransactionDB<MultiThreaded>> {
        self.instance.as_ref()
    }
}
