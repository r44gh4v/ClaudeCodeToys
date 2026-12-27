# Settings reference (test page)

> This page was written for this project's tests. It follows the layout of
> Anthropic's settings reference so the parser can be exercised, and names
> real settings, but every sentence in it is this project's own. It is not a
> copy of the published page and is not complete.

## Index

| Key | What it does | Topic | Where it works |
| :-- | :-- | :-- | :-- |
| [`model`](#model) | Choose the model new sessions start with | Model and responses | Any file |
| [`language`](#language) | Ask for replies in a particular language | Model and responses | Any file |
| [`permissions.defaultMode`](#permissions-defaultmode) | How strictly Claude asks before acting | Permission settings | Any file |
| [`permissions.allow`](#permissions-allow) | Actions that never need a question | Permission settings | Any file |
| [`allowedMcpServers`](#allowedmcpservers) | Limit which MCP servers may be set up | MCP | Any file |
| [`allowManagedHooksOnly`](#allowmanagedhooksonly) | Run only the hooks an organisation provides | Hooks and automation | Managed |
| [`autoCompactEnabled`](#autocompactenabled) | Shorten long conversations automatically | Memory and context | Any file |
| [`autoCompactWindow`](#autocompactwindow) | How long a conversation may grow before it is shortened | Memory and context | Any file |
| [`cleanupPeriodDays`](#cleanupperioddays) | How many days session records are kept | Memory and context | Any file |
| [`promptCacheTtl`](#promptcachettl) | How long reused context stays stored | Model and responses | Any file |
| [`env`](#env) | Environment variables given to every session | Other | Any file |
| [`autoConnectIde`](#autoconnectide) | Link to an open editor when a session starts | Interface and terminal | Global config |
| [`includeCoAuthoredBy`](#includecoauthoredby) | Deprecated: the `attribution` setting replaces it | Git and attribution | Any file |
| [`teammateDefaultModel`](#teammatedefaultmodel) | Removed in v2.1.234. It no longer has any effect | Model and responses | Any file |

## Settings

### `model`

Choose the model new sessions start with. Leave it out to use the one your account defaults to.

* **Type**: string, the name of a model
* **Default**: unset
* **Per-session overrides**: `--model`, `ANTHROPIC_MODEL`

```json
{ "model": "sonnet" }
```

### `language`

Ask for replies in a particular language.

* **Type**: string, the name of a language, for example `"japanese"` or `"spanish"`
* **Default**: unset

### `permissions.defaultMode`

How strictly Claude asks before acting when a session begins.

* **Type**: string, one of:
  * `"default"`: Asks the first time each kind of action comes up
  * `"acceptEdits"`: Accepts file edits without asking, and still asks before running commands
  * `"plan"`: Looks and proposes, and changes nothing
  * `"auto"`: Decides for itself which actions are safe enough
  * `"dontAsk"`: Refuses anything that was not allowed in advance
  * `"bypassPermissions"`: Asks about nothing at all
  * `"manual"`: Asks about every action
* **Default**: `"default"`
* **Per-session overrides**: `--permission-mode`

### `permissions.allow`

Actions that never need a question.

* **Type**: array of strings
* **Default**: `[]`

### `allowedMcpServers`

Limit which MCP servers may be set up on this computer.

* **Type**: array of objects
* **Default**: unset

### `allowManagedHooksOnly`

Run only the hooks an organisation provides and ignore everyone else's.

* **Type**: Boolean
* **Default**: `false`

### `autoCompactEnabled`

Shorten long conversations automatically when they near the limit.

* **Type**: Boolean
* **Default**: `true`

### `autoCompactWindow`

How long a conversation may grow, counted in tokens, before it is shortened.

* **Type**: integer from 100000 to 1000000
* **Default**: unset

### `cleanupPeriodDays`

How many days session records are kept before they are deleted.

* **Type**: integer
* **Default**: 30

### `promptCacheTtl`

How long reused context stays stored.

* **Type**: string
* **Default**: unset

### `env`

Environment variables given to every session and to the programs it starts.

* **Type**: object mapping names to string values
* **Default**: `{}`

### `autoConnectIde`

Link to an open editor when a session starts.

* **Type**: Boolean
* **Default**: `false`

### `includeCoAuthoredBy`

Deprecated: the `attribution` setting replaces it.

* **Type**: Boolean
* **Default**: `true`

### `teammateDefaultModel`

Removed in v2.1.234. It no longer has any effect.

* **Type**: string
* **Default**: unset
