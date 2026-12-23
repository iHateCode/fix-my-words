//! OpenRouter's model list, and which models and thinking levels the person chose from it.

use serde::Deserialize;
use serde_json::{Value, json};
use unicode_segmentation::UnicodeSegmentation;

use crate::core::resources;
use crate::types;

/// Highest first, like OpenRouter's own lists.
pub const ALL_EFFORTS: [&str; 7] = ["max", "xhigh", "high", "medium", "low", "minimal", "none"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CatalogueError {
    Unreadable,
}

/// `efforts` holds the thinking levels to offer; empty when the model has no such setting.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub efforts: Vec<String>,
}

impl Model {
    /// "none" where the model allows it, otherwise the last one listed, which is the lowest.
    pub fn default_effort(&self) -> Option<&str> {
        let none = self.efforts.iter().find(|effort| *effort == "none");
        none.or(self.efforts.last()).map(String::as_str)
    }
}

#[derive(Deserialize)]
struct List {
    data: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    name: String,
    reasoning: Option<Reasoning>,
}

#[derive(Deserialize)]
struct Reasoning {
    supported_efforts: Option<Vec<String>>,
    mandatory: Option<bool>,
}

impl From<Entry> for Model {
    fn from(entry: Entry) -> Model {
        let efforts = entry.reasoning.map_or(vec![], |reasoning| {
            // OpenRouter's documentation: no list means that every level is accepted.
            let mut efforts = reasoning
                .supported_efforts
                .unwrap_or_else(|| ALL_EFFORTS.map(String::from).to_vec());
            if reasoning.mandatory == Some(true) {
                efforts.retain(|effort| effort != "none");
            }
            efforts
        });
        Model {
            id: entry.id,
            name: entry.name,
            efforts,
        }
    }
}

/// The answer of `GET /models`, sorted by name.
pub fn parse_models(json: &str) -> Result<Vec<Model>, CatalogueError> {
    let list: List = serde_json::from_str(json).map_err(|_| CatalogueError::Unreadable)?;
    let mut models: Vec<Model> = list.data.into_iter().map(Model::from).collect();
    models.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(models)
}

/// The level to use for a saved model and level once the list is known. A level that the model does not
/// offer would make OpenRouter refuse every request, and each fix would silently go to the backup.
pub fn corrected_effort(models: &[Model], id: &str, saved: Option<&str>) -> Option<String> {
    let Some(model) = models.iter().find(|model| model.id == id) else {
        return saved.map(String::from);
    };
    match saved {
        Some(effort) if model.efforts.iter().any(|offered| offered == effort) => Some(effort),
        _ => model.default_effort(),
    }
    .map(String::from)
}

/// The last four characters of a key of 12 or more characters, otherwise an empty text.
pub fn key_ending(key: &str) -> String {
    let characters: Vec<&str> = key.graphemes(true).collect();
    if characters.len() < 12 {
        return String::new();
    }
    characters[characters.len() - 4..].concat()
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ModelChoice {
    pub id: String,
    pub effort: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Choices {
    pub main: ModelChoice,
    pub backup: ModelChoice,
}

impl Default for Choices {
    fn default() -> Choices {
        let models = resources::models();
        let choice = |model: types::Model| ModelChoice {
            id: model.id,
            effort: model.effort,
        };
        Choices {
            main: choice(models.primary),
            backup: choice(models.backup),
        }
    }
}

impl From<Choices> for types::Models {
    fn from(choices: Choices) -> types::Models {
        let model = |choice: ModelChoice| types::Model {
            id: choice.id,
            effort: choice.effort,
        };
        types::Models {
            primary: model(choices.main),
            backup: model(choices.backup),
        }
    }
}

/// Reads the settings file. A missing or broken file, or a missing part, gives the default for that part.
pub fn read_choices(text: Option<&str>) -> Choices {
    let file: Value = text
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    let default = Choices::default();
    Choices {
        main: read_choice(&file["main"]).unwrap_or(default.main),
        backup: read_choice(&file["backup"]).unwrap_or(default.backup),
    }
}

fn read_choice(part: &Value) -> Option<ModelChoice> {
    let id = part["id"].as_str().filter(|id| !id.is_empty())?;
    let effort = match &part["effort"] {
        Value::Null => None,
        effort => Some(effort.as_str()?.to_string()),
    };
    Some(ModelChoice {
        id: id.to_string(),
        effort,
    })
}

pub fn write_choices(choices: &Choices) -> String {
    let part = |choice: &ModelChoice| json!({ "id": choice.id, "effort": choice.effort });
    json!({ "main": part(&choices.main), "backup": part(&choices.backup) }).to_string()
}
