//! Downloading newer reference information, when the user allows it.
//!
//! This is the only network use the app has. It is off until the user turns
//! it on, runs only when asked, reads a fixed list of public addresses and
//! keeps facts, not wording. Anything unexpected leaves what was in use.

use std::sync::Arc;

use cct_contracts::dto::ReferenceStatus;
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::docs_catalog::DocsCatalog;
use cct_domain::preferences::REFERENCE_DOWNLOAD;
use cct_domain::registry::{CapabilityKind, DocumentedCapabilities};
use tokio::sync::Mutex;

use crate::knowledge::{Knowledge, ReferenceData};
use crate::ports::{AppFiles, Clock, PrefRepo, ReferenceFetcher};

/// The settings reference, environment variables, command line and hooks
/// pages, in the order the parser takes them.
const PAGES: [&str; 4] = [
    "https://code.claude.com/docs/en/settings-reference.md",
    "https://code.claude.com/docs/en/env-vars.md",
    "https://code.claude.com/docs/en/cli-reference.md",
    "https://code.claude.com/docs/en/hooks.md",
];
const SCHEMA: &str = "https://www.schemastore.org/claude-code-settings.json";
/// Several times the size of the largest of these today.
const MAX_BYTES: usize = 2 * 1024 * 1024;
const DOCUMENTED_FILE: &str = "reference/documented-capabilities.json";
const SCHEMA_FILE: &str = "reference/settings-schema.json";
const KINDS: [CapabilityKind; 5] =
    [CapabilityKind::Setting, CapabilityKind::EnvVar, CapabilityKind::CliOption, CapabilityKind::CliCommand, CapabilityKind::HookEvent];

pub struct ReferenceService {
    knowledge: Arc<Knowledge>,
    fetcher: Arc<dyn ReferenceFetcher>,
    files: Arc<dyn AppFiles>,
    prefs: Arc<dyn PrefRepo>,
    clock: Arc<dyn Clock>,
    /// A download with less than this share of what ships with the app is
    /// taken to be a page that could not be read properly.
    minimum_share: std::sync::Mutex<f64>,
    changing: Mutex<()>,
}

impl ReferenceService {
    pub fn new(
        knowledge: Arc<Knowledge>,
        fetcher: Arc<dyn ReferenceFetcher>,
        files: Arc<dyn AppFiles>,
        prefs: Arc<dyn PrefRepo>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { knowledge, fetcher, files, prefs, clock, minimum_share: std::sync::Mutex::new(0.5), changing: Mutex::new(()) }
    }

    /// For sample data and tests, whose pages are far shorter than the real ones.
    #[cfg(any(test, feature = "testing"))]
    pub fn accept_short_pages(&self) {
        *self.minimum_share.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = 0.0;
    }

    async fn allowed(&self) -> ApiResult<bool> {
        let prefs = self.prefs.all().await?;
        Ok(prefs.iter().any(|entry| entry.key == REFERENCE_DOWNLOAD && entry.value == serde_json::Value::Bool(true)))
    }

    pub async fn status(&self) -> ApiResult<ReferenceStatus> {
        let bundled = ReferenceData::bundled().documented.fetched_at;
        let in_use = self.knowledge.current().documented.fetched_at.clone();
        Ok(ReferenceStatus {
            allowed: self.allowed().await?,
            downloaded: in_use != bundled,
            read_at: in_use,
            addresses: PAGES.iter().chain([&SCHEMA]).map(|url| (*url).to_owned()).collect(),
        })
    }

    /// Puts in use what the preference allows: the downloaded copy if there
    /// is a usable one newer than the app's own, and otherwise the app's own.
    /// With downloading turned off the copy is deleted.
    pub async fn apply_choice(&self) -> ApiResult<()> {
        let _guard = self.changing.lock().await;
        let bundled = ReferenceData::bundled();
        if !self.allowed().await? {
            self.files.remove(DOCUMENTED_FILE).await?;
            self.files.remove(SCHEMA_FILE).await?;
            self.files.remove_dir_if_empty("reference").await?;
            self.knowledge.replace(bundled);
            return Ok(());
        }
        let documented = self.files.read(DOCUMENTED_FILE).await?.and_then(|bytes| serde_json::from_slice::<DocumentedCapabilities>(&bytes).ok());
        let schema = self.files.read(SCHEMA_FILE).await?.and_then(|bytes| String::from_utf8(bytes).ok());
        if let (Some(documented), Some(schema)) = (documented, schema)
            && documented.fetched_at > bundled.documented.fetched_at
        {
            let data = ReferenceData::new(documented, &schema);
            if self.check(&data, &bundled).is_ok() {
                self.knowledge.replace(data);
                return Ok(());
            }
        }
        self.knowledge.replace(bundled);
        Ok(())
    }

    /// Downloads, checks and puts in use. Nothing changes unless all of it
    /// arrives and reads properly.
    pub async fn update(&self) -> ApiResult<ReferenceStatus> {
        if !self.allowed().await? {
            return Err(ApiError::new(ErrorCode::InvalidInput, "Downloading reference information is turned off. Turn it on in Preferences first."));
        }
        {
            let _guard = self.changing.lock().await;
            let mut pages = Vec::new();
            for url in PAGES {
                pages.push(self.text(url).await?);
            }
            let schema = self.text(SCHEMA).await?;
            let catalog = DocsCatalog::parse(&self.clock.now(), &pages[0], &pages[1], &pages[2], &pages[3]);
            let documented = DocumentedCapabilities::from_catalog(&catalog).facts_only();
            let stored = serde_json::to_vec(&documented).map_err(|e| ApiError::internal("The information could not be stored.").with_detail(e.to_string()))?;
            let data = ReferenceData::new(documented, &schema);
            self.check(&data, &ReferenceData::bundled())?;
            self.files.write(DOCUMENTED_FILE, &stored).await?;
            self.files.write(SCHEMA_FILE, schema.as_bytes()).await?;
            self.knowledge.replace(data);
        }
        self.status().await
    }

    async fn text(&self, url: &str) -> ApiResult<String> {
        let failed = |why: String| {
            ApiError::new(ErrorCode::Internal, "The reference information could not be downloaded. What was in use is still in use.")
                .with_detail(format!("{url}: {why}"))
        };
        let bytes = self.fetcher.fetch(url, MAX_BYTES).await.map_err(|error| failed(error.to_string()))?;
        if bytes.len() > MAX_BYTES {
            return Err(failed("the answer was larger than expected".to_owned()));
        }
        String::from_utf8(bytes).map_err(|_| failed("the answer was not text".to_owned()))
    }

    fn check(&self, data: &ReferenceData, bundled: &ReferenceData) -> ApiResult<()> {
        let share = *self.minimum_share.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let enough = |got: usize, shipped: usize| got > 0 && got as f64 >= shipped as f64 * share;
        let pages = KINDS.iter().all(|kind| enough(data.documented.count(*kind), bundled.documented.count(*kind)));
        if pages && !data.schema.cut_off && enough(data.schema.properties.len(), bundled.schema.properties.len()) {
            return Ok(());
        }
        Err(ApiError::new(
            ErrorCode::Unsupported,
            "What was downloaded could not be read properly: its layout may have changed. What was in use is still in use.",
        ))
    }
}
