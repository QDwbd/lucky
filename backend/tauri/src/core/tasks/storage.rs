// store is a interface to save and restore task states
use super::{
    events::TaskEvent,
    task::{TaskEventID, TaskID, TaskManager},
    utils::{Error, Result},
};
use crate::core::{storage::Storage, tasks::task::Task};
use log::debug;
use std::{
    str,
    sync::{Arc, OnceLock},
};

pub struct EventsGuard;

/// EventsGuard is a bridge between the task events and the storage
impl EventsGuard {
    pub fn global() -> &'static Arc<EventsGuard> {
        static EVENTS: OnceLock<Arc<EventsGuard>> = OnceLock::new();

        EVENTS.get_or_init(|| Arc::new(EventsGuard))
    }

    /// get_event get a task event by event id
    pub fn get_event(&self, event_id: TaskEventID) -> Result<Option<TaskEvent>> {
        let db = Storage::global()
            .get_instance()
            .ok_or(Error::StorageUnavailable)?;
        let key = format!("task:event:id:{}", event_id);
        let value = db.get(key.as_bytes())?;
        match value {
            Some(mut value) => {
                let event: TaskEvent = simd_json::from_slice(&mut value)?;
                Ok(Some(event))
            }
            None => Ok(None),
        }
    }

    pub fn get_event_ids(&self, task_id: TaskID) -> Result<Option<Vec<TaskEventID>>> {
        let db = Storage::global()
            .get_instance()
            .ok_or(Error::StorageUnavailable)?;
        let key = format!("task:events:task_id:{}", task_id);
        let value = db.get(key.as_bytes())?;
        let value: Vec<TaskEventID> = match value {
            Some(mut value) => simd_json::from_slice(&mut value)?,
            None => return Ok(None),
        };
        Ok(Some(value))
    }

    /// add_event add a new event to the storage
    pub fn add_event(&self, event: &TaskEvent) -> Result<()> {
        // 读-改-写串行，免得并发任务把 event id 弄丢
        static LOCK: OnceLock<parking_lot::Mutex<()>> = OnceLock::new();
        let _guard = LOCK.get_or_init(|| parking_lot::Mutex::new(())).lock();

        let mut event_ids = match self.get_event_ids(event.task_id)? {
            Some(value) => value,
            None => Vec::new(),
        };
        event_ids.push(event.id);
        // 只留最近 100 条，旧的删掉，免得无界增长
        let pruned: Vec<TaskEventID> = if event_ids.len() > 100 {
            event_ids.drain(..event_ids.len() - 100).collect()
        } else {
            Vec::new()
        };

        let db = Storage::global()
            .get_instance()
            .ok_or(Error::StorageUnavailable)?;
        let tx = db.transaction();
        let event_key = format!("task:event:id:{}", event.id);
        let event_ids_key = format!("task:events:task_id:{}", event.task_id);
        let event_value = simd_json::to_vec(event)?;
        let event_ids = simd_json::to_vec(&event_ids)?;
        tx.put(event_key.as_bytes(), event_value)?;
        tx.put(event_ids_key.as_bytes(), event_ids)?;
        for id in pruned {
            tx.delete(format!("task:event:id:{}", id).as_bytes())?;
        }
        tx.commit()?;
        Ok(())
    }

    /// update_event update a event in the storage
    pub fn update_event(&self, event: &TaskEvent) -> Result<()> {
        let db = Storage::global()
            .get_instance()
            .ok_or(Error::StorageUnavailable)?;
        let event_key = format!("task:event:id:{}", event.id);
        let event_value = simd_json::to_vec(event)?;
        db.put(event_key.as_bytes(), event_value)?;
        Ok(())
    }
}

pub trait TaskGuard {
    fn restore(&mut self) -> Result<()>;
    fn dump(&self) -> Result<()>;
}

/// TaskGuard is a bridge between the tasks and the storage
impl TaskGuard for TaskManager {
    fn restore(&mut self) -> Result<()> {
        let db = match Storage::global().get_instance() {
            Some(db) => db,
            None => return Ok(()),
        };
        let iter = db.iterator(rocksdb::IteratorMode::From(
            b"task:id:",
            rocksdb::Direction::Forward,
        ));
        let mut tasks = Vec::new();
        for item in iter {
            let (key, mut value) = item?;
            if !key.starts_with(b"task:id:") {
                break;
            }
            debug!(
                "restore task: {:?} {:?}",
                str::from_utf8(&key).unwrap_or(""),
                str::from_utf8(&value).unwrap_or("")
            );
            match simd_json::from_slice::<Task>(&mut value) {
                Ok(task) => tasks.push(task),
                Err(err) => log::error!(target: "app", "failed to restore task: {err}"),
            }
        }
        self.restore_tasks(tasks);
        Ok(())
    }
    fn dump(&self) -> Result<()> {
        let tasks = self.list();
        let db = match Storage::global().get_instance() {
            Some(db) => db,
            None => return Ok(()),
        };
        let tx = db.transaction();
        let mut keys = Vec::new();
        for task in tasks {
            let key = format!("task:id:{}", task.id);
            let value = simd_json::to_vec(&task)?;
            // 没变化就不重写
            if db.get(key.as_bytes())?.as_deref() != Some(value.as_slice()) {
                tx.put(key.as_bytes(), value)?;
            }
            keys.push(key);
        }
        // 删掉已经不存在的任务记录
        let iter = db.iterator(rocksdb::IteratorMode::From(
            b"task:id:",
            rocksdb::Direction::Forward,
        ));
        for item in iter {
            let (key, _) = item?;
            if !key.starts_with(b"task:id:") {
                break;
            }
            if !keys.iter().any(|k| k.as_bytes() == &*key) {
                tx.delete(&*key)?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
