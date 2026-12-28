//! Reading marketplace and plugin manifests.
//!
//! These files come from whoever published the marketplace, so nothing in
//! them is trusted: sizes and counts are capped, names that could be read
//! as a command option or a path are refused, and a folder a manifest points
//! to has to stay inside the marketplace.

use serde_json::Value as Json;

use crate::redaction::redact_text;

/// Manifests larger than this are not read.
pub const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PLUGINS: usize = 2000;
const MAX_DEPENDENCIES: usize = 50;
/// Skills, agents or commands listed for one plugin.
pub const MAX_COMPONENTS: usize = 100;
const MAX_NAME: usize = 128;
const MAX_TEXT: usize = 600;

/// One plugin as a marketplace lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManifestPlugin {
    pub name: String,
    pub description: Option<String>,
    pub version: Option<String>,
    pub category: Option<String>,
    pub author: Option<String>,
    /// `name`, `name@marketplace`, either followed by a version range.
    pub dependencies: Vec<String>,
    /// The plugin's folder inside the marketplace, when it lives there.
    pub folder: Option<Vec<String>>,
    /// The components the entry declares itself, outside the default folders.
    pub skills: Option<Declared>,
    pub agents: Option<Declared>,
    pub commands: Option<Declared>,
    pub has_hooks: bool,
    pub has_mcp_servers: bool,
}

/// What a `skills`, `agents` or `commands` field declares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Declared {
    /// Paths relative to the plugin, already checked to stay inside it.
    pub paths: Vec<Vec<String>>,
    /// Command names given as the keys of a map.
    pub names: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub plugins: Vec<ManifestPlugin>,
    /// Entries left out because their name is missing or unsafe, or because
    /// the list is too long.
    pub skipped: usize,
}

/// What an `enabledPlugins` entry says about one plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enablement {
    pub on: bool,
    /// The versions named, when the entry is a list of them.
    pub versions: Option<Vec<String>>,
}

/// Reads an `enabledPlugins` entry. The settings schema allows `true`,
/// `false` and a list of text naming versions; a list turns the plugin on.
/// Anything else says nothing.
pub fn enablement(value: &Json) -> Option<Enablement> {
    match value {
        Json::Bool(on) => Some(Enablement { on: *on, versions: None }),
        Json::Array(items) if items.iter().all(Json::is_string) => {
            let shown = items.iter().filter_map(Json::as_str).filter_map(clean).take(MAX_COMPONENTS).map(|version| redact_text(&version)).collect();
            Some(Enablement { on: true, versions: Some(shown) })
        }
        _ => None,
    }
}

/// The plugins whose list of versions a change to a settings file takes away,
/// with those versions. Changing one list into another is not counted.
pub fn dropped_versions(before: &Json, after: &Json) -> Vec<(String, Vec<String>)> {
    let entries = before.get("enabledPlugins").and_then(Json::as_object).into_iter().flatten();
    entries
        .filter_map(|(id, value)| {
            let versions = enablement(value)?.versions.filter(|versions| !versions.is_empty())?;
            let kept = after.get("enabledPlugins").and_then(|map| map.get(id)).is_some_and(Json::is_array);
            (!kept).then(|| (clean(id).unwrap_or_default(), versions))
        })
        .collect()
}

/// A name that can be part of `name@marketplace` on a command line.
pub fn is_plugin_name(name: &str) -> bool {
    name.len() <= MAX_NAME && name.starts_with(|c: char| c.is_alphanumeric()) && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn clean(value: &str) -> Option<String> {
    let text: String = value.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_TEXT).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// A text field fit to show: trimmed, capped, without control characters and
/// with anything shaped like a credential masked.
pub fn text(value: &Json, key: &str) -> Option<String> {
    value.get(key).and_then(Json::as_str).and_then(shown)
}

fn shown(value: &str) -> Option<String> {
    clean(value).map(|text| redact_text(&text))
}

/// The parts of a path written relative to the marketplace, or `None` when
/// it could lead out of it.
pub fn relative_folder(path: &str) -> Option<Vec<String>> {
    if path.starts_with('/') || path.contains(['\\', ':', '\0']) {
        return None;
    }
    let parts: Vec<String> = path.split('/').filter(|part| !part.is_empty() && *part != ".").map(str::to_owned).collect();
    (!parts.iter().any(|part| part == "..")).then_some(parts)
}

/// The component field `key` of a marketplace entry or a `plugin.json`, or
/// `None` when it is absent. It holds a path, a list of paths or, for
/// commands, a map from name to definition.
pub fn declared(value: &Json, key: &str) -> Option<Declared> {
    let mut found = Declared::default();
    let paths: Vec<&str> = match value.get(key)? {
        Json::String(path) => vec![path],
        Json::Array(paths) => paths.iter().filter_map(Json::as_str).collect(),
        Json::Object(map) => {
            found.names = map.keys().filter_map(|name| clean(name)).take(MAX_COMPONENTS).collect();
            Vec::new()
        }
        _ => Vec::new(),
    };
    found.paths = paths.into_iter().take(MAX_COMPONENTS).filter_map(relative_folder).collect();
    Some(found)
}

/// The dependencies a marketplace entry or a `plugin.json` declares.
pub fn dependencies(value: &Json) -> Vec<String> {
    let listed = value.get("dependencies").and_then(Json::as_array).into_iter().flatten();
    listed
        .filter_map(|entry| {
            let (name, marketplace, version) = match entry {
                Json::String(name) => (name.as_str(), None, None),
                _ => (entry.get("name")?.as_str()?, entry.get("marketplace").and_then(Json::as_str), text(entry, "version")),
            };
            let mut shown = clean(name)?;
            if let Some(marketplace) = marketplace.and_then(clean) {
                shown = format!("{shown}@{marketplace}");
            }
            if let Some(version) = version {
                shown = format!("{shown} {version}");
            }
            Some(shown)
        })
        .take(MAX_DEPENDENCIES)
        .collect()
}

fn entry(value: &Json, root: &[String]) -> Option<ManifestPlugin> {
    let name = value.get("name")?.as_str().filter(|name| is_plugin_name(name))?.to_owned();
    // A string is a folder in the marketplace; anything else is downloaded
    // from somewhere else at install time.
    let folder = value.get("source").and_then(Json::as_str).and_then(relative_folder).map(|parts| {
        let inside = value.get("source").and_then(Json::as_str).is_some_and(|source| source.starts_with("./"));
        if inside { parts } else { root.iter().cloned().chain(parts).collect() }
    });
    let author = match value.get("author") {
        Some(Json::String(author)) => shown(author),
        Some(author) => text(author, "name"),
        None => None,
    };
    Some(ManifestPlugin {
        name,
        description: text(value, "description"),
        version: text(value, "version"),
        category: text(value, "category"),
        author,
        dependencies: dependencies(value),
        folder,
        skills: declared(value, "skills"),
        agents: declared(value, "agents"),
        commands: declared(value, "commands"),
        has_hooks: value.get("hooks").is_some(),
        has_mcp_servers: value.get("mcpServers").is_some(),
    })
}

/// Parses `.claude-plugin/marketplace.json`. The error says what is wrong
/// with the file as a whole.
pub fn parse_marketplace(content: &str) -> Result<Manifest, String> {
    if content.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("it is too large".to_owned());
    }
    // The strict parser limits how deeply values may nest.
    let value: Json = serde_json::from_str(content.trim_start_matches('\u{feff}')).map_err(|error| format!("it is not valid JSON (line {})", error.line()))?;
    let listed = value.get("plugins").and_then(Json::as_array).ok_or("it has no list of plugins")?;
    let root = value.get("metadata").and_then(|m| m.get("pluginRoot")).and_then(Json::as_str).and_then(relative_folder).unwrap_or_default();
    let mut manifest = Manifest::default();
    for item in listed {
        match entry(item, &root) {
            Some(plugin) if manifest.plugins.len() < MAX_PLUGINS && !manifest.plugins.iter().any(|p| p.name == plugin.name) => manifest.plugins.push(plugin),
            _ => manifest.skipped += 1,
        }
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_a_marketplace_offers() {
        let manifest = parse_marketplace(
            r#"{"name":"m","plugins":[
                {"name":"a","description":"A","version":"1.0.0","category":"tools","author":{"name":"Ann"},
                 "source":"./plugins/a","dependencies":["b",{"name":"c","marketplace":"other","version":"^2"}],
                 "skills":["./skills/one"],"mcpServers":{}},
                {"name":"b","source":{"source":"github","repo":"o/r"}}]}"#,
        )
        .expect("manifest");
        let a = &manifest.plugins[0];
        assert_eq!(a.folder.as_deref(), Some(&["plugins".to_owned(), "a".to_owned()][..]));
        assert_eq!(a.dependencies, ["b", "c@other ^2"]);
        assert_eq!((a.author.as_deref(), a.version.as_deref()), (Some("Ann"), Some("1.0.0")));
        assert_eq!(a.skills.as_ref().expect("skills").paths, [["skills", "one"]]);
        assert!(a.agents.is_none() && a.commands.is_none());
        assert!(a.has_mcp_servers && !a.has_hooks);
        assert_eq!(manifest.plugins[1].folder, None);
        assert_eq!(manifest.skipped, 0);
    }

    #[test]
    fn a_plugin_root_applies_to_bare_folder_names() {
        let manifest =
            parse_marketplace(r#"{"metadata":{"pluginRoot":"./all"},"plugins":[{"name":"a","source":"a"},{"name":"b","source":"./b"}]}"#).expect("manifest");
        assert_eq!(manifest.plugins[0].folder.as_deref(), Some(&["all".to_owned(), "a".to_owned()][..]));
        assert_eq!(manifest.plugins[1].folder.as_deref(), Some(&["b".to_owned()][..]));
    }

    #[test]
    fn component_fields_take_a_path_a_list_or_a_map() {
        let value: Json = serde_json::from_str(r#"{"agents":"./a/x.md","commands":{"about":{},"status":{}},"skills":["./s/","../out",7]}"#).expect("json");
        assert_eq!(declared(&value, "agents").expect("agents").paths, [["a", "x.md"]]);
        assert_eq!(declared(&value, "commands").expect("commands").names, ["about", "status"]);
        assert_eq!(declared(&value, "skills").expect("skills").paths, [["s"]]);
        assert_eq!(declared(&value, "outputStyles"), None);
    }

    #[test]
    fn hostile_input_is_refused_or_left_out() {
        let manifest = parse_marketplace(
            r#"{"plugins":[
                {"name":"--scope"},{"name":"a b"},{"name":"x@y"},{"name":"../up"},{"name":7},null,
                {"name":"ok","source":"../../etc","description":"one\u001b[31mtwo","skills":["../x"]},
                {"name":"ok"},
                {"name":"abs","source":"/etc"},{"name":"drive","source":"C:\\x"}]}"#,
        )
        .expect("manifest");
        let names: Vec<&str> = manifest.plugins.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["ok", "abs", "drive"]);
        assert!(manifest.plugins.iter().all(|p| p.folder.is_none()));
        assert_eq!(manifest.plugins[0].description.as_deref(), Some("one [31mtwo"));
        assert!(manifest.plugins[0].skills.as_ref().is_some_and(|skills| skills.paths.is_empty()));
        assert_eq!(manifest.skipped, 7);
        assert!(parse_marketplace(&"[".repeat(100_000)).is_err());
        assert!(parse_marketplace("{}").is_err());
        assert!(parse_marketplace(&" ".repeat(MAX_MANIFEST_BYTES as usize + 1)).is_err());
    }
}
