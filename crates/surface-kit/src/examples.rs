use serde::{Deserialize, Serialize};
use surface::{
    Model,
    view::{Moment, Money},
};

#[derive(Model, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Given {
    pub when: Moment,
    pub cost: Money,
    pub places: Vec<String>,
}
impl Default for Given {
    fn default() -> Given {
        Given {
            when: Moment(1_772_575_200),
            cost: Money { minor: 2_450, currency: "AUD".into() },
            places: ["Harbour", "Harrow", "Hillside", "Holt", "Riverside", "Rowan", "Station", "Stonebridge"].map(String::from).into(),
        }
    }
}
/// The same, as `schema.json` has it, for an example that is read while the program runs.
pub const SCHEMA: &str = r#"{"when":"moment","cost":"money","places":["text"]}"#;
