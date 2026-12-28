# Connecting tools

Two things give Claude Code new abilities: MCP servers and plugins.

## MCP servers

An MCP server is a program or web service that offers Claude extra tools, such as reading your issue tracker or searching documentation. Anthropic explains [how Claude Code uses them](https://code.claude.com/docs/en/mcp).

### Add one

1. Open **MCP servers** and press **Add server**.
2. Give it a name.
3. Under **Who is it for**, choose **Me, everywhere**, **Project (shared)** or **Me, this project**.
4. Under **Kind**, choose **A program on this computer** or **A web address**.
5. Fill in what the server's own instructions tell you, then press **Add server**.

**Check connections** asks first, because checking starts your local servers and contacts the remote ones.

A server that a project brings along waits for your say: **Approve** it, or leave it off. On the server's card you can also use **Copy or move**, **Change** and **Remove**.

### Before you trust a server

- A local server is a program that runs as you. It can read what you can read. Add only ones whose maker you know.
- A remote server receives what Claude sends to it. Think about what your project holds.
- A password or key does not belong in a file your team shares. The app refuses to write one there, or writes a placeholder such as `${API_KEY}` that each person fills in on their own computer.

## Plugins

A plugin is a package: it can bring skills, agents, commands, hooks and MCP servers in one go. Plugins come from marketplaces, which are lists that somebody publishes. Anthropic explains [plugins](https://code.claude.com/docs/en/plugins) and [finding them](https://code.claude.com/docs/en/discover-plugins).

On the **Plugins** page:

- **Marketplaces** and **Add marketplace** manage where plugins are found.
- **Browse marketplaces** shows what they offer.
- **Install a plugin** installs one by name.
- **Installed** shows what you have, with a switch to turn each one on or off.

Installing, updating and removing are done by Claude Code itself. The app shows the command and what it prints.

### Before you install a plugin

A plugin can run programs on your computer through its hooks and servers, at moments you do not choose. Look at what it contains, and at who publishes the marketplace. After installing, the **Hooks** page lists the hooks it added. If in doubt, leave it out.
