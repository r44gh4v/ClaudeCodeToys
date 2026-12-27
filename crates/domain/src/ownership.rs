//! Who a listed thing belongs to.
//!
//! Every entity the app lists has exactly one owner, and the owner decides
//! what may be done with it. The backend assigns the value and refuses what
//! it forbids; the interface only shows it and leaves out the controls.

use serde::{Deserialize, Serialize};

use crate::scope::ConfigScope;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Owner {
    /// Ships with this app: profiles, themes, document templates. Can be
    /// copied, not changed.
    BuiltIn,
    /// Created or set by this user, for all their projects, including the
    /// themes and templates kept in the app's data folder.
    User,
    /// Belongs to a project folder, shared or kept local.
    Project,
    /// Installed by a Claude Code plugin.
    Plugin,
    /// Set by an organisation.
    Managed,
    /// State Claude Code keeps for itself, changed only through its own commands.
    Cli,
}

impl Owner {
    /// Whether the app may change or delete something with this owner.
    pub fn editable(self) -> bool {
        matches!(self, Owner::User | Owner::Project)
    }

    /// Why something with this owner cannot be changed here. `None` when it can.
    pub fn read_only_reason(self) -> Option<&'static str> {
        match self {
            Owner::User | Owner::Project => None,
            Owner::BuiltIn => Some("This ships with ClaudeCodeToys and cannot be changed. Make a copy to have your own version."),
            Owner::Plugin => Some("This comes from a plugin. Turn the plugin off or uninstall it instead."),
            Owner::Managed => Some("This is set by your organisation and cannot be changed here."),
            Owner::Cli => Some("Claude Code keeps this for itself. It changes only through Claude Code's own commands."),
        }
    }

    /// The owner of something the app keeps for itself, such as a theme or
    /// a document template: shipped with the app, or made by this user.
    pub fn of_app_item(built_in: bool) -> Self {
        if built_in { Owner::BuiltIn } else { Owner::User }
    }

    /// The owner of something that lives at a settings level and that the
    /// file policy allows to be written (`writable`). A file at a user or
    /// project level that may not be written is one Claude Code maintains.
    pub fn at(scope: ConfigScope, writable: bool) -> Self {
        match scope {
            ConfigScope::Managed => Owner::Managed,
            _ if !writable => Owner::Cli,
            ConfigScope::User => Owner::User,
            ConfigScope::Project | ConfigScope::Local => Owner::Project,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_user_and_a_project_own_things_that_can_be_changed() {
        for owner in [Owner::User, Owner::Project] {
            assert!(owner.editable());
            assert_eq!(owner.read_only_reason(), None);
        }
        for owner in [Owner::BuiltIn, Owner::Plugin, Owner::Managed, Owner::Cli] {
            assert!(!owner.editable());
            assert!(owner.read_only_reason().is_some(), "{owner:?} says why");
        }
    }

    #[test]
    fn the_owner_follows_the_level_and_the_file_policy() {
        assert_eq!(Owner::at(ConfigScope::User, true), Owner::User);
        assert_eq!(Owner::at(ConfigScope::Project, true), Owner::Project);
        assert_eq!(Owner::at(ConfigScope::Local, true), Owner::Project);
        assert_eq!(Owner::at(ConfigScope::Managed, true), Owner::Managed, "never editable, whatever the file system allows");
        assert_eq!(Owner::at(ConfigScope::Managed, false), Owner::Managed);
        assert_eq!(Owner::at(ConfigScope::User, false), Owner::Cli, "a synced skill, plugin state");
    }

    #[test]
    fn what_the_app_ships_can_be_copied_and_what_the_user_made_can_be_changed() {
        assert_eq!(Owner::of_app_item(true), Owner::BuiltIn);
        assert!(!Owner::of_app_item(true).editable(), "a built-in theme or template is read-only");
        assert_eq!(Owner::of_app_item(false), Owner::User);
        assert!(Owner::of_app_item(false).editable());
    }

    #[test]
    fn the_wire_names_are_stable() {
        let names: Vec<String> = [Owner::BuiltIn, Owner::User, Owner::Project, Owner::Plugin, Owner::Managed, Owner::Cli]
            .iter()
            .map(|owner| serde_json::to_string(owner).expect("json"))
            .collect();
        assert_eq!(names, ["\"builtIn\"", "\"user\"", "\"project\"", "\"plugin\"", "\"managed\"", "\"cli\""]);
    }
}
