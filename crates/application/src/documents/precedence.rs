//! Marks the skills, commands and agents that Claude Code passes over for
//! another of the same name. The order itself is in `cct_domain::precedence`.

use cct_contracts::dto::{ConfigScope, DocItem, DocKind, DocNameArgs, DocWinner, DocsOverview, Owner, PathStyle};
use cct_contracts::error::ApiResult;
use cct_domain::documents::{check_name, noun};
use cct_domain::frontmatter::Frontmatter;
use cct_domain::pathutil::same_path;
use cct_domain::precedence::{Claim, Level, agent_name, command_name, skill_name_loads, winners};

use super::DocumentService;
use crate::projects::registered_root;

/// The note on a skill that came from a claude.ai account. It has a longer
/// name of its own as well, so nothing is claimed about it.
pub(super) const SYNCED: &str = "Synced from your claude.ai account";

/// The kinds to read so that names can be compared: skills and commands are
/// typed the same way.
pub(super) fn with_rivals(kinds: &[DocKind]) -> Vec<DocKind> {
    let mut all = kinds.to_vec();
    for (kind, rival) in [(DocKind::Skill, DocKind::Command), (DocKind::Command, DocKind::Skill)] {
        if all.contains(&kind) && !all.contains(&rival) {
            all.push(rival);
        }
    }
    all
}

/// What a document that was read claims to be called. `item.name` is still the
/// skill's folder or the command's path here.
pub(super) fn claim(kind: DocKind, scope: ConfigScope, item: &DocItem, note: Option<&str>, header: &Frontmatter) -> Option<Claim> {
    let level = Level::of(scope);
    let readable = header.error.is_none();
    let (name, hides, can_be_hidden) = match kind {
        DocKind::Skill if note != Some(SYNCED) && skill_name_loads(&item.name) => {
            // A name of its own in the header may still reach it.
            let other = header.fields.get("name").and_then(serde_json::Value::as_str).is_some_and(|name| name.trim() != item.name);
            (item.name.clone(), readable, !other)
        }
        DocKind::Command => (command_name(&item.name), readable, true),
        DocKind::Agent => (agent_name(header)?.to_owned(), true, true),
        _ => return None,
    };
    Some(Claim { kind, level, name, hides, can_be_hidden })
}

/// Whose a file is, as it is said in a sentence.
fn owners(level: Level) -> &'static str {
    match level {
        Level::Managed => "your organisation's",
        Level::User => "your own",
        Level::Project => "this project's",
        Level::Plugin => "a plugin's",
    }
}

/// Why `winner` is used and `loser` is not.
fn why(winner: &Claim, loser: &Claim, loser_listed: &str) -> String {
    let what = noun(winner.kind);
    if loser.level == Level::Plugin {
        return format!(
            "Asking for \"{}\" reaches {} {what} of that name. This one can still be asked for as \"{loser_listed}\".",
            loser.name,
            owners(winner.level)
        );
    }
    if winner.kind != loser.kind {
        return "There is a skill with the same name, and Claude Code uses a skill before a command.".to_owned();
    }
    match winner.level {
        Level::Managed => format!("Your organisation's {what} has the same name, and it comes first."),
        Level::User => format!("Your own {what} has the same name, and for skills and commands yours comes before a project's."),
        Level::Project | Level::Plugin => format!("This project's {what} has the same name, and for agents a project's comes before your own."),
    }
}

/// The claims that were made, each with the item it belongs to.
fn made(claims: &[Option<Claim>]) -> (Vec<usize>, Vec<Claim>) {
    claims.iter().enumerate().filter_map(|(at, claim)| claim.clone().map(|claim| (at, claim))).unzip()
}

/// Says on each item that is passed over which one is used instead.
/// `claims` holds one entry per item, in the same order.
pub(super) fn mark(style: PathStyle, items: &mut [DocItem], claims: &[Option<Claim>]) {
    let (owner, claims) = made(claims);
    for (at, winner) in winners(&claims).into_iter().enumerate() {
        let Some(winner) = winner else { continue };
        let (loser, won) = (owner[at], &items[owner[winner]]);
        // One file listed at two levels is not in its own way.
        if same_path(style, &items[loser].file.path, &won.file.path) {
            continue;
        }
        items[loser].shadowed_by =
            Some(DocWinner { kind: won.kind, scope: won.scope, path: won.file.path.clone(), why: why(&claims[winner], &claims[at], &items[loser].name) });
    }
}

impl DocumentService {
    /// What a new, copied or renamed document would run into under this name.
    /// Nothing for kinds whose names are not compared, or a name that would be
    /// refused anyway.
    pub async fn check_new_name(&self, args: &DocNameArgs) -> ApiResult<Vec<String>> {
        let name = args.name.trim();
        if !matches!(args.kind, DocKind::Skill | DocKind::Command | DocKind::Agent) || check_name(name).is_err() {
            return Ok(Vec::new());
        }
        let env = self.environments.ready(&args.environment).await?;
        let root = match &args.project_root {
            Some(root) => Some(registered_root(&*self.projects, &env, root).await?),
            None => None,
        };
        let projects = self.projects.list(Some(&env.id)).await?;
        let mut list = DocsOverview { items: Vec::new(), locations: Vec::new(), field_sets: Vec::new(), notes: Vec::new() };
        let mut claims = Vec::new();
        for kind in with_rivals(&[args.kind]) {
            self.documents_of(&env, root.as_deref(), &projects, kind, &mut list, &mut claims).await;
        }

        let source = args.source.as_deref().and_then(|source| list.items.iter().position(|item| same_path(env.path_style, &item.file.path, source)));
        // A command copied or renamed where it is keeps its group.
        let group = source
            .map(|at| &list.items[at])
            .filter(|item| args.kind == DocKind::Command && item.kind == DocKind::Command && item.scope == args.scope)
            .and_then(|item| item.name.rsplit_once('/'))
            .map(|(group, _)| format!("{group}/"))
            .unwrap_or_default();
        if args.renaming
            && let Some(at) = source
        {
            claims[at] = None;
        }
        let (owner, mut claims) = made(&claims);
        let before = winners(&claims);
        let new = claims.len();
        claims.push(Claim { kind: args.kind, level: Level::of(args.scope), name: command_name(&format!("{group}{name}")), hides: true, can_be_hidden: true });
        let after = winners(&claims);

        let mut warnings = Vec::new();
        if let Some(winner) = after[new] {
            warnings.push(format!("Claude Code would not use it. {}", why(&claims[winner], &claims[new], name)));
        }
        for at in 0..new {
            if after[at] != Some(new) || before[at].is_some() {
                continue;
            }
            let item = &list.items[owner[at]];
            let what = noun(item.kind);
            warnings.push(if item.owner == Owner::Plugin {
                format!("Asking for \"{}\" would reach it, no longer the {what} \"{}\".", claims[at].name, item.name)
            } else {
                format!("Claude Code would use it in place of {} {what} \"{}\".", owners(claims[at].level), item.name)
            });
        }
        Ok(warnings)
    }
}
