//! The reference information in use: what ships with the app, or a newer
//! copy the user chose to download. Discovery and the value checks read it
//! from here, so a change takes effect without a restart.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use cct_domain::registry::{DocumentedCapabilities, SettingTexts};
use cct_domain::schema::{SchemaCatalog, parse_settings_schema};

use crate::values::SettingValues;

/// Facts read from Anthropic's reference pages; none of their wording.
/// Rebuilt with `cargo run -p cct-application --bin reference-data -- documented`.
const BUNDLED_DOCUMENTED: &str = include_str!("../data/documented-capabilities.json");
/// The settings schema from JSON Schema Store, Apache-2.0.
pub(crate) const BUNDLED_SCHEMA: &str = include_str!("../data/claude-code-settings.schema.json");
/// This project's own title and sentence for each setting. They ship with the
/// app only: a downloaded refresh does not carry or replace them.
const BUNDLED_TEXTS: &str = include_str!("../data/setting-texts.json");

/// The titles and summaries of the settings.
pub(crate) fn setting_texts() -> &'static SettingTexts {
    static TEXTS: LazyLock<SettingTexts> = LazyLock::new(|| serde_json::from_str(BUNDLED_TEXTS).unwrap_or_default());
    &TEXTS
}

/// One set of reference information.
pub struct ReferenceData {
    pub documented: DocumentedCapabilities,
    pub schema: SchemaCatalog,
    /// What the checks before a save are made from.
    pub values: SettingValues,
    /// Changes with the app release, the information itself and the setting
    /// texts, so that lists built from another set are built again.
    pub stamp: String,
}

impl ReferenceData {
    pub fn new(documented: DocumentedCapabilities, schema_text: &str) -> Self {
        let schema = serde_json::from_str::<serde_json::Value>(schema_text).map(|json| parse_settings_schema(&json)).unwrap_or_default();
        let mut hasher = DefaultHasher::new();
        serde_json::to_string(&documented).unwrap_or_default().hash(&mut hasher);
        schema_text.hash(&mut hasher);
        BUNDLED_TEXTS.hash(&mut hasher);
        let stamp = format!("{}+{:x}", env!("CARGO_PKG_VERSION"), hasher.finish());
        let values = SettingValues::from_sources(&schema, &documented);
        Self { documented, schema, values, stamp }
    }

    pub fn bundled() -> Self {
        Self::new(serde_json::from_str(BUNDLED_DOCUMENTED).unwrap_or_default(), BUNDLED_SCHEMA)
    }
}

/// The set in use.
pub struct Knowledge {
    current: RwLock<Arc<ReferenceData>>,
}

impl Knowledge {
    pub fn bundled() -> Self {
        Self { current: RwLock::new(Arc::new(ReferenceData::bundled())) }
    }

    pub fn current(&self) -> Arc<ReferenceData> {
        self.current.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn replace(&self, data: ReferenceData) {
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(data);
    }
}
