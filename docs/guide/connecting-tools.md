# Connecting tools

Two things give Claude Code new abilities: MCP servers and plugins.

## MCP servers

An MCP server is a program or web service that offers Claude extra tools, such as reading your issue tracker or searching documentation. Anthropic explains [how Claude Code uses them](https://code.claude.com/docs/en/mcp).

### Add one

1. Open **MCP servers** and press **Add server**.
2. Give it a name.
3. Under **Who is it for**, choose **You, everywhere**. With a project chosen in the bar at the top, you can also choose everyone on that project (the server is then shared with your team), or yourself in that project only.
4. Under **Kind**, choose **A program on this computer** or **A web address**.
5. Fill in what the server's own instructions tell you, then press **Add server**.

**Check connections** asks first, because checking starts your local servers and contacts the remote ones.

Some web services want you to sign in. After a check, the server's row says so: press **Sign in** to see a command, copy it, run it in a terminal, and finish in the browser. **Sign out**, in the server's details, removes that sign-in again after asking you.

A server that a project brings along waits for your say: **Approve** it, or **Refuse** it. One you turned off shows **Turn on**. Open a server's row to see its details, with **Change**, **Copy or move** and **Remove**. **Import** and **Export** are in the three-dot menu at the top of the page.

A server that is only yours, in every project or in one, is kept by Claude Code itself. Adding, changing or removing one is not recorded in **History**, so a removal cannot be undone. Before you remove one, note its address or command and any key it needs. A server shared with everyone on a project is in a file in the project, and changes to that file made here are recorded.

### Before you trust a server

- A local server is a program that runs as you. It can read what you can read. Add only ones whose maker you know.
- A remote server receives what Claude sends to it. Think about what your project holds.
- A password or key does not belong in a file your team shares. The **Add server** and **Change** forms and **Copy or move** refuse a value there that looks like a password or key, or put a placeholder such as `${API_KEY}` in its place, which each person fills in on their own computer. **Edit as text** does not check, and no check catches everything, so look before you commit the file.

## Plugins

A plugin is a package: it can bring skills, agents, commands, hooks and MCP servers in one go. Plugins come from marketplaces, which are lists that somebody publishes. Anthropic explains [plugins](https://code.claude.com/docs/en/plugins) and [finding them](https://code.claude.com/docs/en/discover-plugins).

On the **Plugins** page:

- The sentence at the top says whom a change is for: you, everyone on the project, or only you in it.
- **Marketplaces** and **Add marketplace** manage where plugins are found.
- **Browse marketplaces** shows what they offer.
- **Install by name**, at the end of that list, installs a plugin whose name you know.
- Before anything is installed, the app asks: which plugin, from which marketplace, and what it brings when that is already known. **Cancel** leaves everything as it was.
- **Installed** shows what you have, with a switch to turn each one on or off, and **Update** and **Uninstall** in the three-dot menu of its row. Press a plugin's name to see what it contains, where it came from and who it is installed for. Turning one on asks you first, because what it brings then runs.

Installing, updating and removing plugins and marketplaces are done by Claude Code itself. The app shows the command and what it prints. None of this is recorded in **History**.

### Before you install a plugin

A plugin can run programs on your computer through its hooks and servers, at moments you do not choose. Look at what it contains, and at who publishes the marketplace. After installing, the **Hooks** page lists the hooks it added. If in doubt, leave it out.
