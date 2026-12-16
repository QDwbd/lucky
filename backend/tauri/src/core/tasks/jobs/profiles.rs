use super::super::{
    executor::{AsyncJobExecutor, TaskExecutor},
    task::{Task, TaskID, TaskManager, TaskSchedule},
    utils::{Error as TaskError, TaskCreationError},
};
use crate::{config::Config, feat};
use anyhow::Result;
use async_trait::async_trait;
use parking_lot::Mutex;
use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    hash::{Hash, Hasher},
    sync::{Arc, OnceLock},
    time::Duration,
};

const INITIAL_TASK_ID: TaskID = 10000000; // 留一个初始的 TaskID，避免和其他任务的 ID 冲突

type Minutes = u64;
type ProfileUID = String;

#[derive(Clone)]
pub struct ProfileUpdater(ProfileUID);

#[async_trait]
impl AsyncJobExecutor for ProfileUpdater {
    async fn execute(&self) -> Result<()> {
        log::info!(target: "app", "running timer task `{}`", self.0);
        match feat::update_profile(self.0.clone(), None).await {
            Ok(_) => Ok(()),
            Err(err) => {
                log::error!(target: "app", "failed to update profile: {err}");
                Err(err)
            }
        }
    }
}

enum ProfileTaskOp {
    Add(TaskID, Minutes),
    Remove(TaskID),
    Update(TaskID, Minutes),
}

pub struct ProfilesJobGuard {
    task_map: HashMap<ProfileUID, (TaskID, u64)>,
}

impl ProfilesJobGuard {
    pub fn global() -> &'static Arc<Mutex<Self>> {
        static GUARD: OnceLock<Arc<Mutex<ProfilesJobGuard>>> = OnceLock::new();

        GUARD.get_or_init(|| {
            Arc::new(Mutex::new(Self {
                task_map: HashMap::new(),
            }))
        })
    }

    /// restore timer
    pub fn init(&mut self) -> Result<()> {
        self.refresh();

        let cur_timestamp = chrono::Local::now().timestamp();

        let task_map = &self.task_map;

        if let Some(items) = Config::profiles().latest().get_items() {
            items
                .iter()
                .filter_map(|item| {
                    // mins to seconds
                    let interval = (item.option.as_ref()?.update_interval?)
                    .checked_mul(60)
                    .map(|secs| secs as i64)?;
                    let updated = item.updated? as i64;

                    if interval > 0 && cur_timestamp - updated >= interval {
                        Some(item)
                    } else {
                        None
                    }
                })
                .for_each(|item| {
                    if let Some(uid) = item.uid.as_ref() {
                        if let Some((task_id, _)) = task_map.get(uid) {
                            crate::log_err!(TaskManager::global().write().advance_task(*task_id));
                        }
                    }
                })
        }

        Ok(())
    }

    /// Correctly update all cron tasks
    pub fn refresh(&mut self) {
        let diff_map = self.diff();
        for (uid, diff) in diff_map.into_iter() {
            // 只有真的成功了才改 task_map，失败就保持原样，下次 refresh 会重试
            // （remove 报 NotFound 说明任务本来就没了，按成功算）
            match diff {
                ProfileTaskOp::Add(task_id, interval) => {
                    let task = new_task(task_id, &uid, interval);
                    match TaskManager::global().write().add_task(task) {
                        Ok(_) => {
                            self.task_map.insert(uid, (task_id, interval));
                        }
                        Err(err) => log::error!(target: "app", "add profile task failed: {err}"),
                    }
                }
                ProfileTaskOp::Remove(task_id) => {
                    match TaskManager::global().write().remove_task(task_id) {
                        Ok(_)
                        | Err(TaskError::CreateTaskFailed(TaskCreationError::NotFound)) => {
                            self.task_map.remove(&uid);
                        }
                        Err(err) => {
                            log::error!(target: "app", "remove profile task failed: {err}")
                        }
                    }
                }
                ProfileTaskOp::Update(task_id, interval) => {
                    let mut task_manager = TaskManager::global().write();
                    let removed = match task_manager.remove_task(task_id) {
                        Ok(_)
                        | Err(TaskError::CreateTaskFailed(TaskCreationError::NotFound)) => true,
                        Err(err) => {
                            log::error!(target: "app", "remove profile task failed: {err}");
                            false
                        }
                    };
                    if removed {
                        let task = new_task(task_id, &uid, interval);
                        match task_manager.add_task(task) {
                            Ok(_) => {
                                self.task_map.insert(uid, (task_id, interval));
                            }
                            Err(err) => {
                                log::error!(target: "app", "add profile task failed: {err}");
                                // 旧任务已删、新任务没建成，清掉记录下次按 Add 重试
                                self.task_map.remove(&uid);
                            }
                        }
                    }
                }
            }
        }
    }
    /// generate the diff map for refresh
    fn diff(&self) -> HashMap<ProfileUID, ProfileTaskOp> {
        let mut diff_map = HashMap::new();

        let timer_map = &self.task_map;

        let new_map = gen_map();

        timer_map.iter().for_each(|(uid, (tid, val))| {
            let new_val = new_map.get(uid).unwrap_or(&0);

            if *new_val == 0 {
                diff_map.insert(uid.clone(), ProfileTaskOp::Remove(*tid));
            } else if new_val != val {
                diff_map.insert(uid.clone(), ProfileTaskOp::Update(*tid, *new_val));
            }
        });

        new_map.iter().for_each(|(uid, val)| {
            if timer_map.get(uid).is_none() {
                let task_id = get_task_id(uid);
                diff_map.insert(uid.clone(), ProfileTaskOp::Add(task_id, *val));
            }
        });

        diff_map
    }
}

/// generate a uid -> update_interval map
fn gen_map() -> HashMap<ProfileUID, Minutes> {
    let mut new_map = HashMap::new();

    if let Some(items) = Config::profiles().latest().get_items() {
        for item in items.iter() {
            if item.option.is_some() {
                let option = item.option.as_ref().unwrap();
                // 间隔最多一年，免得异常值把定时器弄溢出
                let interval = option.update_interval.unwrap_or(0).min(60 * 24 * 365);

                if interval > 0 {
                    if let Some(uid) = item.uid.clone() {
                        new_map.insert(uid, interval);
                    }
                }
            }
        }
    }

    new_map
}

/// get_task_id Get a u64 task id by profile uid

fn get_task_id(uid: &str) -> TaskID {
    let mut hash = DefaultHasher::new();
    uid.hash(&mut hash);
    let task_id = hash.finish();
    if task_id < INITIAL_TASK_ID {
        INITIAL_TASK_ID + task_id
    } else {
        task_id
    }
}

fn new_task(task_id: TaskID, profile_uid: &str, interval: Minutes) -> Task {
    Task {
        id: task_id,
        name: format!("profile-updater-{}", profile_uid),
        executor: TaskExecutor::Async(Box::new(ProfileUpdater(profile_uid.to_owned().to_string()))),
        schedule: TaskSchedule::Interval(Duration::from_secs(
            interval.checked_mul(60).unwrap_or(u64::MAX),
        )),
        ..Task::default()
    }
}
