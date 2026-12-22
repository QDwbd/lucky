

mod windows;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Sysproxy {
    pub enable: bool,
    pub host: String,
    pub port: u16,
    pub bypass: String,

    pub auto_config_url: Option<String>,
}

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("failed to parse string `{0}`")]
    ParseStr(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error("system call failed")]
    SystemCallFailed(#[from] windows::SystemCallFailed),
}

pub type Result<T> = std::result::Result<T, Error>;
