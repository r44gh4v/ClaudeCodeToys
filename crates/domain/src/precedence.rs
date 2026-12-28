//! Which of two skills, commands or agents with one name Claude Code uses.
//! The order is written here and nowhere else.
//!
//! Only what Anthropic's skills and sub-agents pages state is claimed. Output
//! styles, rules and instruction files have no such order here, and neither do
//! the skills and commands of a plugin, which carry the plugin's name.

use crate::documents::DocKind;
use crate::frontmatter::Frontmatter;
use crate::scope::ConfigScope;

/// Where a skill, command or agent comes from, as far as names go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// Deployed by an organisation.
    Managed,
    User,
    Project,
    Plugin,
}

impl Level {
    /// The level of a file that no plugin brought.
    pub fn of(scope: ConfigScope) -> Self {
        match scope {
            ConfigScope::Managed => Level::Managed,
            ConfigScope::User => Level::User,
            ConfigScope::Project | ConfigScope::Local => Level::Project,
        }
    }
}

/// What is typed as `/name`, the one used first. A skill comes before a
/// command wherever each of them lives.
const TYPED: [(DocKind, Level); 6] = [
    (DocKind::Skill, Level::Managed),
    (DocKind::Skill, Level::User),
    (DocKind::Skill, Level::Project),
    (DocKind::Command, Level::Managed),
    (DocKind::Command, Level::User),
    (DocKind::Command, Level::Project),
];

/// Agents, the one used first. Unlike skills, a project's comes before the
/// user's own.
const AGENTS: [(DocKind, Level); 4] =
    [(DocKind::Agent, Level::Managed), (DocKind::Agent, Level::Project), (DocKind::Agent, Level::User), (DocKind::Agent, Level::Plugin)];

/// The list a file competes in and its place there.
fn place(kind: DocKind, level: Level) -> Option<(usize, usize)> {
    [&TYPED[..], &AGENTS[..]].iter().enumerate().find_map(|(list, order)| order.iter().position(|entry| *entry == (kind, level)).map(|at| (list, at)))
}

/// Whether the first of two files with the same name is used instead of the second.
pub fn takes_over(first: (DocKind, Level), second: (DocKind, Level)) -> bool {
    match (place(first.0, first.1), place(second.0, second.1)) {
        (Some((list, at)), Some((other, after))) => list == other && at < after,
        _ => false,
    }
}

/// One file's claim to a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub kind: DocKind,
    pub level: Level,
    /// The name Claude Code knows it by.
    pub name: String,
    /// Claude Code is certain to load it, so it can stand in the way of others.
    pub hides: bool,
    /// Nothing else is known to reach it, so it can be said to be passed over.
    pub can_be_hidden: bool,
}

/// For each claim, the one used in its place, as an index into `claims`.
pub fn winners(claims: &[Claim]) -> Vec<Option<usize>> {
    claims
        .iter()
        .map(|loser| {
            if !loser.can_be_hidden {
                return None;
            }
            claims
                .iter()
                .enumerate()
                .filter(|(_, other)| other.hides && other.name == loser.name && takes_over((other.kind, other.level), (loser.kind, loser.level)))
                .min_by_key(|(at, other)| (place(other.kind, other.level), *at))
                .map(|(at, _)| at)
        })
        .collect()
}

/// The name a command is typed as: its path below the commands folder, with
/// a `:` for each folder.
pub fn command_name(relative: &str) -> String {
    relative.replace('/', ":")
}

/// Whether Claude Code loads a skill folder of this name at all.
pub fn skill_name_loads(folder: &str) -> bool {
    !(folder.eq_ignore_ascii_case("synced") || folder == "anthropic-skills" || folder.starts_with("anthropic-skills:"))
}

/// The name Claude Code knows an agent by, or `None` for a file it would not
/// load as one: without a readable header that has a usable name and a
/// description.
pub fn agent_name(frontmatter: &Frontmatter) -> Option<&str> {
    if frontmatter.error.is_some() {
        return None;
    }
    let text = |key: &str| frontmatter.fields.get(key).and_then(crate::Json::as_str).map(str::trim).filter(|value| !value.is_empty());
    let name = text("name")?;
    text("description")?;
    (!name.starts_with('-') && !name.contains(':') && name.chars().count() <= 256).then_some(name)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::frontmatter::parse;

    type Named = (DocKind, Level);

    const KINDS: [DocKind; 6] = [DocKind::Skill, DocKind::Command, DocKind::Agent, DocKind::OutputStyle, DocKind::Rule, DocKind::Memory];
    const LEVELS: [Level; 4] = [Level::Managed, Level::User, Level::Project, Level::Plugin];

    #[test]
    fn every_pair_is_decided_as_documented() {
        use DocKind::{Agent, Command, Skill};
        use Level::{Managed, Plugin, Project, User};
        // Said once more, pair by pair, so a change of the order is a change here.
        let used_instead: [(Named, &[Named]); 9] = [
            ((Skill, Managed), &[(Skill, User), (Skill, Project), (Command, Managed), (Command, User), (Command, Project)]),
            ((Skill, User), &[(Skill, Project), (Command, Managed), (Command, User), (Command, Project)]),
            ((Skill, Project), &[(Command, Managed), (Command, User), (Command, Project)]),
            ((Command, Managed), &[(Command, User), (Command, Project)]),
            ((Command, User), &[(Command, Project)]),
            ((Agent, Managed), &[(Agent, Project), (Agent, User), (Agent, Plugin)]),
            ((Agent, Project), &[(Agent, User), (Agent, Plugin)]),
            ((Agent, User), &[(Agent, Plugin)]),
            ((Agent, Plugin), &[]),
        ];
        for first_kind in KINDS {
            for first_level in LEVELS {
                for second_kind in KINDS {
                    for second_level in LEVELS {
                        let (first, second) = ((first_kind, first_level), (second_kind, second_level));
                        let expected = used_instead.iter().any(|(winner, losers)| *winner == first && losers.contains(&second));
                        assert_eq!(takes_over(first, second), expected, "{first:?} over {second:?}");
                    }
                }
            }
        }
    }

    fn claim(kind: DocKind, level: Level, name: &str) -> Claim {
        Claim { kind, level, name: name.into(), hides: true, can_be_hidden: true }
    }

    #[test]
    fn the_first_in_the_order_wins_and_only_over_the_same_name() {
        let claims = [
            claim(DocKind::Skill, Level::Project, "deploy"),
            claim(DocKind::Command, Level::User, "deploy"),
            claim(DocKind::Skill, Level::User, "deploy"),
            claim(DocKind::Skill, Level::Project, "release"),
            claim(DocKind::Agent, Level::User, "deploy"),
        ];
        assert_eq!(winners(&claims), [Some(2), Some(2), None, None, None]);
    }

    #[test]
    fn a_file_that_may_not_load_hides_nothing_and_one_reachable_otherwise_is_not_hidden() {
        let mut broken = claim(DocKind::Skill, Level::User, "deploy");
        broken.hides = false;
        let project = claim(DocKind::Skill, Level::Project, "deploy");
        assert_eq!(winners(&[broken.clone(), project.clone()]), [None, None]);

        let mut renamed = project;
        renamed.can_be_hidden = false;
        assert_eq!(winners(&[claim(DocKind::Skill, Level::User, "deploy"), renamed]), [None, None]);
    }

    #[test]
    fn two_at_one_level_do_not_hide_each_other_but_both_hide_what_comes_after() {
        let claims =
            [claim(DocKind::Agent, Level::Project, "review"), claim(DocKind::Agent, Level::Project, "review"), claim(DocKind::Agent, Level::User, "review")];
        assert_eq!(winners(&claims), [None, None, Some(0)]);
    }

    #[test]
    fn names_are_the_ones_claude_code_uses() {
        assert_eq!(command_name("frontend/component"), "frontend:component");
        assert!(skill_name_loads("deploy"));
        assert!(!skill_name_loads("Synced"));
        assert!(!skill_name_loads("anthropic-skills"));

        let loaded = parse("---\nname: reviewer\ndescription: Looks over a change.\n---\nBody\n");
        assert_eq!(agent_name(&loaded), Some("reviewer"));
        for skipped in [
            "No header at all\n",
            "---\nname: reviewer\n---\n",
            "---\ndescription: Looks over a change.\n---\n",
            "---\nname: a:b\ndescription: d\n---\n",
            "---\nname: -a\ndescription: d\n---\n",
            "---\nname: reviewer\ndescription: [\n---\n",
        ] {
            assert_eq!(agent_name(&parse(skipped)), None, "{skipped:?}");
        }
    }
}
