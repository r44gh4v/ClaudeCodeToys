# Every operation, and what guards it

The interface can ask the backend for the operations below and for nothing else. They are the commands and streamed requests of the contract (`crates/contracts`). A script test fails when an operation is missing here, when a row names one that no longer exists, or when a named test is gone.

These hold for all of them:

- Only the app's main window may send a request (`only_the_main_window_may_use_the_apps_commands`), and a request the contract does not know is refused (`unknown_commands_are_rejected`).
- A request that reads or changes a project's files, or runs a command in its folder, is refused unless you added that folder to the app (`settings_overview_reports_provenance`, `a_command_ends_with_one_last_word_and_runs_only_in_a_registered_project`, `a_connection_check_runs_only_in_a_registered_project`).
- Each of your files the interface asks to read, save or show is checked against the list of files the app may open (`file_policy_is_enforced`, `links_cannot_escape_the_allowed_folders`). The app's own themes and templates, and an export, have rules of their own, in their rows.
- Two things the interface names are not checked against that list. A folder to add as a project must be the full path of a folder that exists, and not a whole drive, the filesystem root or your home folder (`projects_are_registered_discovered_and_validated`, `a_project_that_is_a_link_to_the_home_folder_is_refused`). The words of a `claude` command, a folder of a plugin or marketplace among them, go to Claude Code once the command is on the list of those the app runs (`management_allow_list`).

"Backend" under "Asks first" means the request is refused unless it says you agreed. "Page" means the page asks before it sends the request, and the request itself carries no answer.

## Configuration files and history

| Operation | Reads or changes | What guards it | Asks first | Test |
|---|---|---|---|---|
| `config_read` | Reads one file, as stored | The list of files the app may open; the text editors hide a file that holds a credential until you ask | No | `file_policy_is_enforced`, `a_document_that_holds_a_credential_says_so_and_nothing_else_shows_it` |
| `config_preview` | Reads one file and works out the change; writes nothing | The same list; credentials masked in the diff | No | `secrets_are_masked_in_previews_and_history` |
| `config_commit` | Saves, creates or deletes one file | Refused if the file changed since it was read, or is your organisation's; an existing file is copied to History first | Backend, for looser protection. The page also shows the diff first for some saves, such as adding or changing a hook or a server, applying a profile, an import or a rewritten layout; others are saved at once, with Undo | `loosening_security_needs_confirmation`, `concurrent_modification_is_detected`, `file_policy_is_enforced`, `nothing_is_written_when_the_backup_cannot_be_recorded` |
| `history_list` | Reads the app's record of changes | Credentials are not in the listed text | No | `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text`, `history_can_be_searched_and_counts_past_three_hundred` |
| `history_detail` | Reads one change and its difference from the file now | Credentials masked | No | `secrets_are_masked_in_previews_and_history` |
| `history_restore` | Puts one earlier version back | The same checks as a save | Backend, when the save would need it | `bringing_back_a_deleted_loose_skill_is_asked_about` |
| `history_batch` | Reads a change of several files | Holds the steps and their summaries, no file content | No | `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text`, `a_batch_that_is_not_there_is_reported_as_gone` |
| `history_restore_batch` | Undoes a change of several files | Refused if the files moved on since they were shown | Backend, when a file needs it | `undo_all_shows_what_changed_since_and_refuses_to_act_on_a_stale_view`, `undoing_a_copy_whose_settings_were_tightened_since_asks_first` |
| `history_purge` | Deletes old history from the app's database, never your files | Counts first without deleting | Page | `history_is_deleted_by_age_or_entirely_after_being_counted` |
| `history_export` | Writes one earlier version, unmasked, to a file you choose | The save dialog decides the place. On macOS and Linux only you can read the file; on Windows it takes the access rules of the folder you choose | Backend, when it holds a credential | `a_stored_version_can_be_saved_elsewhere_even_when_the_file_cannot_be_read`, `a_private_export_is_readable_by_its_owner_only` |
| `settings_overview` | Reads the settings files, with their values as stored, to edit them | The same list; keys kept in `~/.claude.json` are masked | No | `settings_overview_reports_provenance`, `settings_kept_in_the_global_file_are_shown_masked_and_nothing_else_of_it` |

## Claude Code itself

| Operation | Reads or changes | What guards it | Asks first | Test |
|---|---|---|---|---|
| `environments_list` | Looks for WSL distributions and Claude Code installations | Runs only fixed commands such as `claude --version` | No | `installation_is_detected`, `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text` |
| `environment_status` | The same for one environment | As above | No | `several_installations_are_listed_and_one_is_active`, `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text` |
| `claude_auth_status` | Runs `claude auth status` | Only whether you are signed in and how is passed on | No, its own button | `the_sign_in_status_carries_no_account_details` |
| `claude_update` | Runs `claude update` | Fixed words; output masked; refused while the database cannot be used | Page | `update_runs_only_when_asked_and_masks_what_it_prints`, `update_is_refused_while_the_database_cannot_be_used` |
| `claude_manage` | Runs a plugin, marketplace or MCP management command | A fixed list of subcommands; never one that starts a session or a server | Backend, before installing a plugin. Page, before removing or signing out | `a_plugin_is_installed_only_when_the_user_agreed`, `management_allow_list`, `a_command_ends_with_one_last_word_and_runs_only_in_a_registered_project`, `claude_code_is_not_asked_to_change_anything_while_the_database_cannot_be_used` |
| `run_cancel` | Stops a command the app started | Only the app's own runs, by the name the page gave them | No | `cancelling_one_run_leaves_the_others_and_an_early_cancel_counts` |
| `mcp_edit` | Removes a server and adds the changed one with `claude mcp` | Names that read as options refused; put back if the add fails | No, the form | `a_name_that_reads_as_an_option_is_never_passed_to_claude`, `a_server_is_not_removed_when_it_could_not_be_added_again`, `a_server_is_put_back_when_adding_the_changed_one_gets_no_answer` |
| `mcp_copy` | Copies or moves a server to a level Claude Code keeps for you, with `claude mcp`; never into a project's file | Names that read as options refused; neither half of a move starts unless both can; output masked | No, the form | `a_private_copy_keeps_the_values_and_shows_none`, `a_name_that_reads_as_an_option_is_never_passed_to_claude`, `a_move_is_not_started_when_either_half_could_not_run` |
| `registry_get` | Runs `claude --version` and `--help` to list options | Fixed words only | No | `registry_is_built_from_help_docs_and_schema`, `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text` |
| `registry_bundled` | Reads the list that comes with the app | Starts nothing | No | `the_quick_list_starts_nothing_and_still_names_the_settings` |
| `registry_refresh` | Reads `--help` again | Fixed words only | No | `a_new_cli_version_triggers_rediscovery_and_a_change_notice`, `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text` |
| `registry_changes` | Reads notices about what changed | App data only | No | `a_new_cli_version_triggers_rediscovery_and_a_change_notice` |
| `registry_acknowledge` | Marks a notice as read | App data only | No | `a_new_cli_version_triggers_rediscovery_and_a_change_notice` |
| `cli_compose` | Writes a command line for you to copy; runs nothing | Only options of the list, quoted for the chosen shell | No | `composes_typed_options`, `rejects_unknown_options_and_wrong_types` |

## Projects, documents and templates

| Operation | Reads or changes | What guards it | Asks first | Test |
|---|---|---|---|---|
| `projects_list` | Reads the projects you added | App data only | No | `projects_are_registered_discovered_and_validated` |
| `projects_discover` | Reads the folder names Claude Code has in `~/.claude.json` | Nothing else of that file is taken | No | `projects_are_registered_discovered_and_validated` |
| `projects_add` | Adds a folder to the app's list | A home folder, or a link to it, is refused | No | `a_project_that_is_a_link_to_the_home_folder_is_refused` |
| `projects_update` | Renames a project in the app | The folder is not touched | No | `projects_are_registered_discovered_and_validated` |
| `projects_remove` | Removes a project from the list | The folder is not touched | Page | `projects_are_registered_discovered_and_validated` |
| `docs_list` | Reads skills, commands, agents, styles, rules and instruction files | Credentials masked in what is listed | No | `a_document_that_holds_a_credential_says_so_and_nothing_else_shows_it` |
| `docs_search` | Searches the text of those files | Returns only which files match | No | `search_looks_in_names_descriptions_and_text` |
| `docs_skill_files` | Lists the other files of a skill | Links are not followed | No | `a_skills_other_files_are_listed_without_following_links` |
| `docs_inspect` | Checks a draft; reads and writes nothing | Works on the text sent | No | `what_is_checked_before_a_planned_document_is_shown_masks_a_header_value` |
| `frontmatter_apply` | Changes a field in a draft; writes nothing | Works on the text sent | No | `new_documents_are_planned_then_saved_through_the_pipeline` |
| `docs_check_name` | Says what a new name would collide with | Reads names only | No | `a_new_or_changed_name_says_what_it_would_run_into` |
| `docs_new` | Plans a new document; writes nothing | Saved later by `config_commit` | No | `new_documents_are_planned_then_saved_through_the_pipeline` |
| `docs_new_from_template` | Plans a new document from a template | Saved later by `config_commit` | No | `a_new_document_can_start_from_a_template_the_user_saved` |
| `docs_copy` | Plans a copy; writes nothing | Saved later by `config_commit` | No | `a_copy_is_planned_under_a_new_name_and_writes_nothing` |
| `docs_copy_folder` | Copies a skill with its other files | Never over an existing one; recorded in History | Backend, when the copy can do more | `copying_a_loose_skill_to_another_level_asks_before_anything_is_written`, `duplicating_a_skill_with_other_files_writes_them_all_at_once_as_one_change` |
| `docs_rename` | Renames a document or a skill's folder | Only files of yours or your project's; recorded in History | No, the form | `copies_and_renames_that_must_not_happen_are_refused` |
| `docs_import` | Plans a document from a file you chose | Saved later by `config_commit`, after a review | No | `an_import_is_only_planned_under_the_chosen_name` |
| `docs_export` | Returns a document's text for saving elsewhere | Credentials masked | No | `an_export_holds_the_file_with_credentials_masked` |
| `templates_list` | Reads the templates | App data only | No | `a_document_is_kept_as_a_template_and_starts_new_ones` |
| `templates_save` | Writes a template to the app's data folder | Names and size checked; nothing outside that folder | No | `bad_names_and_texts_are_refused_and_nothing_is_written` |
| `templates_delete` | Deletes a template you saved | Built-in templates refused | Page | `only_the_users_own_templates_can_be_deleted` |

## Hooks, permissions, MCP and plugins

| Operation | Reads or changes | What guards it | Asks first | Test |
|---|---|---|---|---|
| `hooks_list` | Reads hooks from every place | Commands are shown with credentials masked | No | `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text`, `hooks_are_listed_from_every_place_and_broken_entries_are_reported` |
| `hooks_assess` | Looks at command text for destructive commands; runs nothing | Works on the text sent | No | `destructive_hook_commands_are_flagged_wherever_they_already_exist` |
| `hooks_plan_add` | Works out a change that adds hooks | Saved later by `config_commit` | No | `hooks_are_added_after_the_ones_there_and_not_twice` |
| `hooks_import` | Reads hooks from a file you chose; writes nothing | You see each one and add it through a review | No | `everything_that_decides_what_a_hook_does_is_shown` |
| `hooks_export` | Returns hooks for saving elsewhere | Credentials left out | No | `exported_hooks_leave_credentials_out_and_read_back` |
| `permissions_explain` | Explains rule text | Works on the text sent | No | `rules_are_explained` |
| `mcp_list` | Reads MCP servers from their files; starts none | Credentials masked | No | `mcp_servers_from_every_scope_with_secrets_masked` |
| `mcp_check` | Says what is wrong with a server you are adding | Works on the values sent, such as a taken name or an unencrypted address | No | `a_taken_name_is_refused_at_the_level_it_is_taken`, `only_this_computers_own_name_needs_no_encryption` |
| `mcp_cautions` | Warns about hidden characters, or a credential other accounts could read | Works on the values sent and, for a change or copy, the stored entry | No | `a_credential_given_to_claude_code_is_said_to_be_readable_by_other_accounts`, `hidden_characters_are_pointed_out_wherever_text_is_taken_in` |
| `mcp_check_connections` | Runs `claude mcp list`, which starts your local servers and contacts the remote ones | Only in a project you added; output masked | Backend | `a_connection_check_starts_nothing_until_it_is_confirmed`, `a_connection_check_runs_only_in_a_registered_project`, `a_connection_check_shows_no_value_the_server_list_hides` |
| `mcp_plan_edit` | Works out a change to a project's `.mcp.json` | Saved later by `config_commit`. A stored credential is not sent back: a changed argument list keeps it masked, and `config_commit` puts it back from the file | No | `a_project_server_is_edited_in_place_through_the_review`, `a_changed_list_of_arguments_keeps_the_stored_values_in_the_backend`, `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text` |
| `mcp_plan_copy` | Works out a copy or move | A copy into a shared project file holds references instead of credentials, and a move that would lose a value is refused; writes nothing | No | `a_copy_into_a_shared_file_holds_references_only`, `copying_refuses_what_it_should` |
| `mcp_import` | Reads servers from a file you chose; writes nothing | Credentials become references; each entry is shown before you add it | No | `exported_servers_leave_credentials_out_and_read_back` |
| `mcp_export` | Returns servers for saving elsewhere | Credentials left out | No | `exported_servers_leave_credentials_out_and_read_back` |
| `plugins_list` | Reads installed plugins | Text from a plugin is capped and masked | No | `text_from_a_downloaded_plugin_is_capped_and_cleaned`, `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text` |
| `plugins_catalog` | Reads downloaded marketplaces | Never reads outside them | No | `the_catalogue_lists_downloaded_marketplaces_and_stays_inside_them` |

## Profiles, checks and usage

| Operation | Reads or changes | What guards it | Asks first | Test |
|---|---|---|---|---|
| `profiles_list` | Reads your profiles | App data only | No | `a_deleted_profile_comes_back_as_it_was` |
| `profiles_save` | Saves a profile in the app | Values checked; built-in ones refused; no settings file changed | No | `a_profile_with_a_value_of_the_wrong_shape_is_not_saved`, `what_the_user_does_not_own_is_listed_with_its_owner_and_cannot_be_changed` |
| `profiles_delete` | Deletes a profile | Built-in ones refused; can be undone | Page | `what_the_user_does_not_own_is_listed_with_its_owner_and_cannot_be_changed` |
| `profiles_restore` | Brings a deleted profile back | App data only | No | `a_deleted_profile_comes_back_as_it_was` |
| `profiles_check` | Says what a profile would loosen | Works on the values sent | No | `a_profile_is_checked_setting_by_setting` |
| `profiles_plan` | Works out the change that applies a profile | Saved later by `config_commit`; other settings kept | No | `profiles_save_plan_and_apply_without_touching_other_settings` |
| `profiles_capture` | Makes a profile from a settings file | Credentials dropped | No | `capturing_a_file_drops_credentials` |
| `profiles_compare` | Compares a profile with another or with a file | Credentials masked | No | `profiles_are_compared_with_credentials_masked` |
| `profiles_export` | Returns a profile for saving elsewhere | No credential in it | No | `a_credential_inside_a_command_never_reaches_a_profile` |
| `profiles_import` | Reads a profile file you chose; saves nothing | Opens as a draft; credentials left out | No | `a_profile_survives_export_and_import_unchanged`, `a_credential_inside_a_command_never_reaches_a_profile` |
| `diagnostics_run` | Reads the configuration and looks for programs it names | Never runs a program named in a file | No | `missing_programs_are_found_without_running_anything` |
| `sandbox_check` | Looks for the programs the sandbox needs | Fixed commands only | No | `a_sandbox_without_its_programs_is_reported_on_linux_and_wsl` |
| `usage_summary` | Reads session files for token counts | Message text is not kept | No | `usage_is_read_from_transcripts_and_cached`, `a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text` |
| `conversations_list` | Lists recent conversations | No message text is returned | No | `conversations_are_listed_without_a_word_of_them` |

## The app itself

| Operation | Reads or changes | What guards it | Asks first | Test |
|---|---|---|---|---|
| `app_info` | The app's version and folders | Reads nothing of yours | No | `only_what_the_app_may_read_can_be_shown_in_the_file_manager` |
| `prefs_all` | Reads the app's preferences | App data only | No | `external_links_and_preferences_are_validated` |
| `prefs_set` | Changes one preference, including the one that allows downloads | Names and values checked | No | `known_preferences_are_stored_only_in_a_shape_the_interface_reads` |
| `prefs_export` | Returns preferences for saving elsewhere | Holds preferences only | No | `an_export_imports_back_to_the_same_preferences` |
| `prefs_import` | Reads a preferences file you chose; changes nothing | You choose which areas to apply | No | `a_file_that_is_not_preferences_is_refused_with_the_reason` |
| `themes_list` | Reads your themes | App data only | No | `a_theme_is_created_listed_changed_renamed_and_deleted` |
| `themes_save` | Writes a theme to the app's data folder | Only known design tokens and safe values | No | `values_are_checked_before_anything_is_written` |
| `themes_rename` | Renames a theme | App data only | No | `a_theme_is_created_listed_changed_renamed_and_deleted` |
| `themes_delete` | Deletes a theme | App data only; other names refused | Page | `a_theme_is_created_listed_changed_renamed_and_deleted`, `folders_copied_in_by_hand_are_listed_with_the_reason_when_they_cannot_be_used` |
| `themes_export` | Returns a theme for saving elsewhere | One file of values | No | `a_theme_goes_out_as_one_file_and_comes_back_the_same` |
| `themes_import` | Adds a theme from a file you chose | The same checks as a save; never over another theme | No | `a_theme_goes_out_as_one_file_and_comes_back_the_same` |
| `reference_status` | Says which reference information is in use | App data only | No | `a_download_is_used_kept_as_facts_and_dropped_when_turned_off` |
| `reference_update` | Downloads reference information | Nothing is fetched until you turn the setting on | No, its own button | `nothing_is_fetched_until_it_is_allowed` |
| `database_status` | Says whether the app's database works | App data only | No | `corrupt_database_is_left_alone_until_it_is_set_aside` |
| `database_start_fresh` | Sets the unusable database aside and starts a new one | The old one is kept | Page | `corrupt_database_is_left_alone_until_it_is_set_aside` |
| `app_data` | Says where the app's data is and whether it can be removed | Reads nothing of yours | No | `removing_the_data_is_offered_and_done_by_the_host` |
| `app_data_reveal` | Opens the data folder | That folder only | No | `removing_the_data_is_offered_and_done_by_the_host` |
| `app_data_remove` | Removes the app's data and closes the app | Refused for a folder that overlaps one of Claude Code's | Page | `a_linked_parent_or_a_config_folder_that_overlaps_is_refused` |
| `app_licenses` | Returns the licence texts | Built into the app | No | `the_licences_travel_with_the_app` |
| `open_external` | Opens a link in your browser | `https` only | No | `external_links_and_preferences_are_validated` |
| `reveal_path` | Shows a file or project folder in the file manager | The list of files the app may open | No | `only_what_the_app_may_read_can_be_shown_in_the_file_manager` |
| `export_save` | Writes text to a file you choose in the save dialog | The page only suggests a plain name | No, the dialog | `an_export_is_written_only_where_the_dialog_says` |
| `window_report` | Says whether there is unsaved text, or closes the window | No files | No | `closes_at_once_when_nothing_is_unsaved` |

The folder picker (`dialog:allow-open`) is the one thing the window does outside these operations. It returns the folder you chose.
