use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Deserialize, Serialize)]
pub struct LuckyStrategy {
    pub external_controller_port_strategy: ExternalControllerPortStrategy,
}

#[derive(Default, Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExternalControllerPortStrategy {
    Fixed,
    Random,
    #[default]
    AllowFallback,
}

impl super::IVerge {
    pub fn get_external_controller_port_strategy(&self) -> ExternalControllerPortStrategy {
        self.lucky_strategy
            .as_ref()
            .unwrap_or(&LuckyStrategy::default())
            .external_controller_port_strategy
            .to_owned()
    }
}
