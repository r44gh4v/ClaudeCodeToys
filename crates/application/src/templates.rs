//! Document templates: starting points for new skills, commands, agents,
//! output styles, rules and instruction files.
//!
//! One template per kind ships with the app (`cct_domain::documents::template`).
//! The user's own are Markdown files in the app's data folder,
//! `templates/<kind>/<name>.md`, saved from a document they have open.
//! A template is only text: it is read, copied into a new document and
//! shown, never run.

use std::sync::Arc;

use cct_contracts::dto::{DocKind, DocTemplate, Owner, SaveTemplateArgs, TemplateRef};
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::appdata::relative_parts;
use cct_domain::documents::{check_name, noun, template, uses_frontmatter, with_name};
use cct_domain::frontmatter;
use cct_domain::redaction::redact_text;

use crate::ports::AppFiles;

/// Largest template kept. Documents are small; this is generous.
pub const MAX_TEMPLATE_BYTES: usize = 64 * 1024;
/// The name of the template that ships with the app, for every kind.
pub const BUILT_IN_NAME: &str = "starter";

/// The folder of a kind, named as the contract names the kind.
fn folder(kind: DocKind) -> &'static str {
    match kind {
        DocKind::Skill => "templates/skill",
        DocKind::Command => "templates/command",
        DocKind::Agent => "templates/agent",
        DocKind::OutputStyle => "templates/output-style",
        DocKind::Rule => "templates/rule",
        DocKind::Memory => "templates/memory",
    }
}

/// One line about a template: its description field, else its first line of text.
fn summary_of(kind: DocKind, text: &str) -> String {
    let parsed = frontmatter::parse(text);
    let described = parsed.fields.get("description").and_then(serde_json::Value::as_str).map(str::trim).filter(|line| !line.is_empty());
    let body = if uses_frontmatter(kind) && parsed.present { parsed.body.as_str() } else { text };
    let line = described
        .map(str::to_owned)
        .unwrap_or_else(|| body.lines().map(|line| line.trim().trim_start_matches('#').trim()).find(|line| !line.is_empty()).unwrap_or_default().to_owned());
    redact_text(&line).chars().take(120).collect()
}

fn built_in(kind: DocKind) -> DocTemplate {
    DocTemplate {
        kind,
        name: BUILT_IN_NAME.to_owned(),
        owner: Owner::of_app_item(true),
        summary: format!(
            "A short outline of {} to fill in.",
            match kind {
                DocKind::Skill => "a skill",
                DocKind::Command => "a command",
                DocKind::Agent => "an agent",
                DocKind::OutputStyle => "an output style",
                DocKind::Rule => "a rule",
                DocKind::Memory => "instructions",
            }
        ),
    }
}

pub struct TemplateService {
    files: Arc<dyn AppFiles>,
}

impl TemplateService {
    pub fn new(files: Arc<dyn AppFiles>) -> Self {
        Self { files }
    }

    fn path(kind: DocKind, name: &str) -> String {
        format!("{}/{name}.md", folder(kind))
    }

    async fn read_user(&self, kind: DocKind, name: &str) -> ApiResult<Option<String>> {
        let Some(bytes) = self.files.read(&Self::path(kind, name)).await? else {
            return Ok(None);
        };
        if bytes.len() > MAX_TEMPLATE_BYTES {
            return Err(ApiError::invalid("That template is too large to use."));
        }
        String::from_utf8(bytes).map(Some).map_err(|_| ApiError::new(ErrorCode::MalformedFile, "That template is not plain text (UTF-8)."))
    }

    /// The built-in template of each kind, then the user's own by name.
    /// Files whose name the app would not give a template are skipped.
    pub async fn list(&self, kinds: &[DocKind]) -> ApiResult<Vec<DocTemplate>> {
        let mut found = Vec::new();
        for kind in kinds {
            found.push(built_in(*kind));
            let mut names: Vec<String> = self
                .files
                .list(folder(*kind))
                .await?
                .into_iter()
                .filter(|entry| !entry.is_dir)
                .filter_map(|entry| entry.name.strip_suffix(".md").map(str::to_owned))
                .filter(|name| check_name(name).is_ok())
                .collect();
            names.sort();
            for name in names {
                // A file that cannot be read is still listed, so it can be deleted.
                let summary = match self.read_user(*kind, &name).await {
                    Ok(Some(text)) => summary_of(*kind, &text),
                    _ => "This template cannot be read.".to_owned(),
                };
                found.push(DocTemplate { kind: *kind, name, owner: Owner::of_app_item(false), summary });
            }
        }
        Ok(found)
    }

    pub async fn save(&self, args: &SaveTemplateArgs) -> ApiResult<DocTemplate> {
        let name = args.name.trim();
        check_name(name).map_err(ApiError::invalid)?;
        if args.text.len() > MAX_TEMPLATE_BYTES {
            return Err(ApiError::invalid(format!("A template can hold up to {} KB of text.", MAX_TEMPLATE_BYTES / 1024)));
        }
        if args.text.trim().is_empty() {
            return Err(ApiError::invalid("There is nothing to keep: the document is empty."));
        }
        let path = Self::path(args.kind, name);
        if relative_parts(&path).is_err() {
            // A name such as `con`, which Windows keeps for a device.
            return Err(ApiError::invalid(format!("\"{name}\" cannot be used as a file name. Choose another name.")));
        }
        if !args.replace && self.files.read(&path).await?.is_some() {
            return Err(ApiError::new(
                ErrorCode::Conflict,
                format!("You already have {} template called \"{name}\". Choose another name, or replace it.", article(noun(args.kind))),
            ));
        }
        self.files.write(&path, args.text.as_bytes()).await?;
        Ok(DocTemplate { kind: args.kind, name: name.to_owned(), owner: Owner::of_app_item(false), summary: summary_of(args.kind, &args.text) })
    }

    /// Deletes a user template. The built-in ones are refused whatever the caller sends.
    pub async fn delete(&self, reference: &TemplateRef) -> ApiResult<()> {
        match reference.owner {
            Owner::User => {}
            Owner::BuiltIn => return Err(ApiError::new(ErrorCode::PermissionDenied, "Templates that ship with ClaudeCodeToys cannot be deleted.")),
            _ => return Err(ApiError::new(ErrorCode::PermissionDenied, "Only templates you saved yourself can be deleted.")),
        }
        check_name(&reference.name).map_err(ApiError::invalid)?;
        let path = Self::path(reference.kind, &reference.name);
        if self.files.read(&path).await?.is_none() {
            return Err(ApiError::not_found("That template is no longer there."));
        }
        self.files.remove(&path).await?;
        self.files.remove_dir_if_empty(folder(reference.kind)).await?;
        self.files.remove_dir_if_empty("templates").await?;
        Ok(())
    }

    /// The starting text of a new document named `name`, from a template.
    /// A `name` line in the template's frontmatter takes the new name.
    pub async fn text_for(&self, kind: DocKind, reference: &TemplateRef, name: &str) -> ApiResult<String> {
        if reference.kind != kind {
            return Err(ApiError::invalid(format!("That template is for {}, not for {}.", article(noun(reference.kind)), article(noun(kind)))));
        }
        let text = match reference.owner {
            Owner::BuiltIn if reference.name == BUILT_IN_NAME => return Ok(template(kind, name)),
            Owner::User => {
                check_name(&reference.name).map_err(ApiError::invalid)?;
                self.read_user(kind, &reference.name).await?.ok_or_else(|| ApiError::not_found("That template is no longer there."))?
            }
            _ => return Err(ApiError::not_found("There is no such template.")),
        };
        if !uses_frontmatter(kind) {
            return Ok(text);
        }
        with_name(&text, name).map_err(|error| ApiError::invalid(format!("The template's frontmatter could not be read: {error}")))
    }
}

/// "a skill", "an agent".
fn article(noun: &str) -> String {
    let article = if noun.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    format!("{article} {noun}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::MemoryAppFiles;
    use pretty_assertions::assert_eq;

    fn service() -> (TemplateService, Arc<MemoryAppFiles>) {
        let files = Arc::new(MemoryAppFiles::new());
        (TemplateService::new(files.clone()), files)
    }

    fn save(kind: DocKind, name: &str, text: &str, replace: bool) -> SaveTemplateArgs {
        SaveTemplateArgs { kind, name: name.into(), text: text.into(), replace }
    }

    const REVIEW: &str = "---\nname: review-pr\ndescription: Review a pull request\nallowed-tools: Read\n---\n\n# Review\n\nCheck the diff.\n";

    #[tokio::test]
    async fn a_document_is_kept_as_a_template_and_starts_new_ones() {
        let (templates, files) = service();
        let saved = templates.save(&save(DocKind::Skill, "code-review", REVIEW, false)).await.expect("save");
        assert_eq!((saved.owner, saved.summary.as_str()), (Owner::User, "Review a pull request"));
        assert_eq!(files.text("templates/skill/code-review.md").as_deref(), Some(REVIEW));

        let listed = templates.list(&[DocKind::Skill, DocKind::Agent]).await.expect("list");
        let names: Vec<(DocKind, &str, Owner)> = listed.iter().map(|t| (t.kind, t.name.as_str(), t.owner)).collect();
        assert_eq!(
            names,
            [(DocKind::Skill, "starter", Owner::BuiltIn), (DocKind::Skill, "code-review", Owner::User), (DocKind::Agent, "starter", Owner::BuiltIn)]
        );

        let user = TemplateRef { kind: DocKind::Skill, owner: Owner::User, name: "code-review".into() };
        let text = templates.text_for(DocKind::Skill, &user, "audit").await.expect("text");
        assert_eq!(text, REVIEW.replace("name: review-pr", "name: audit"), "only the name line changes");
        let starter = TemplateRef { kind: DocKind::Skill, owner: Owner::BuiltIn, name: BUILT_IN_NAME.into() };
        assert_eq!(templates.text_for(DocKind::Skill, &starter, "audit").await.expect("text"), template(DocKind::Skill, "audit"));
        assert!(templates.text_for(DocKind::Agent, &user, "audit").await.expect_err("wrong kind").message.contains("for a skill, not for an agent"));

        // Instruction files have no frontmatter to rename.
        templates.save(&save(DocKind::Memory, "team-rules", "# Rules\n\nname: stays as written\n", false)).await.expect("save");
        let memory = TemplateRef { kind: DocKind::Memory, owner: Owner::User, name: "team-rules".into() };
        assert_eq!(templates.text_for(DocKind::Memory, &memory, "").await.expect("text"), "# Rules\n\nname: stays as written\n");
        assert_eq!(templates.list(&[DocKind::Memory]).await.expect("list")[1].summary, "Rules");
    }

    #[tokio::test]
    async fn a_name_that_is_taken_is_refused_unless_replacing() {
        let (templates, files) = service();
        templates.save(&save(DocKind::Command, "standup", "Say what I did.\n", false)).await.expect("save");
        let error = templates.save(&save(DocKind::Command, "standup", "Something else.\n", false)).await.expect_err("taken");
        assert_eq!(error.code, ErrorCode::Conflict);
        assert!(error.message.contains("already have a command template called \"standup\""), "{}", error.message);
        assert_eq!(files.text("templates/command/standup.md").as_deref(), Some("Say what I did.\n"));
        templates.save(&save(DocKind::Command, "standup", "Something else.\n", true)).await.expect("replace");
        assert_eq!(files.text("templates/command/standup.md").as_deref(), Some("Something else.\n"));
        // The same name for another kind is another template.
        templates.save(&save(DocKind::Rule, "standup", "Rule.\n", false)).await.expect("other kind");
    }

    #[tokio::test]
    async fn bad_names_and_texts_are_refused_and_nothing_is_written() {
        let (templates, files) = service();
        for (name, text, says) in [
            ("../escape", "x", "Use lowercase letters"),
            ("Has Space", "x", "Use lowercase letters"),
            ("con.md", "x", "Use lowercase letters"),
            ("con", "x", "cannot be used as a file name"),
            ("lpt1", "x", "cannot be used as a file name"),
            ("fine", "  \n", "nothing to keep"),
            ("fine", &"x".repeat(MAX_TEMPLATE_BYTES + 1), "up to 64 KB"),
        ] {
            let error = templates.save(&save(DocKind::Agent, name, text, false)).await.expect_err(name);
            assert!(error.message.contains(says), "{name}: {}", error.message);
        }
        assert!(files.paths().is_empty());
    }

    #[tokio::test]
    async fn only_the_users_own_templates_can_be_deleted() {
        let (templates, files) = service();
        templates.save(&save(DocKind::Agent, "tester", "---\nname: tester\ndescription: Tests\n---\nWrite tests.\n", false)).await.expect("save");
        for owner in [Owner::BuiltIn, Owner::Plugin, Owner::Managed, Owner::Cli, Owner::Project] {
            let error = templates.delete(&TemplateRef { kind: DocKind::Agent, owner, name: "tester".into() }).await.expect_err("refused");
            assert_eq!(error.code, ErrorCode::PermissionDenied, "{owner:?}");
        }
        let starter = TemplateRef { kind: DocKind::Agent, owner: Owner::BuiltIn, name: BUILT_IN_NAME.into() };
        assert_eq!(templates.delete(&starter).await.map_err(|e| e.code), Err(ErrorCode::PermissionDenied));

        templates.delete(&TemplateRef { kind: DocKind::Agent, owner: Owner::User, name: "tester".into() }).await.expect("delete");
        assert!(files.paths().is_empty());
        let gone = TemplateRef { kind: DocKind::Agent, owner: Owner::User, name: "tester".into() };
        assert_eq!(templates.delete(&gone).await.map_err(|e| e.code), Err(ErrorCode::NotFound));
        assert_eq!(templates.text_for(DocKind::Agent, &gone, "x").await.map_err(|e| e.code), Err(ErrorCode::NotFound));
    }

    #[tokio::test]
    async fn files_dropped_in_by_hand_are_listed_when_their_name_is_one_the_app_uses() {
        let (templates, files) = service();
        files.put("templates/skill/handmade.md", "Just a body line\n");
        files.put("templates/skill/Not Valid.md", "skipped");
        files.put("templates/skill/notes.txt", "skipped");
        files.put("templates/skill/nested/deep.md", "skipped");
        let listed = templates.list(&[DocKind::Skill]).await.expect("list");
        assert_eq!(listed.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["starter", "handmade"]);
        assert_eq!(listed[1].summary, "Just a body line");
    }
}
