<script lang="ts">
  import { Row, Section, Switch } from "@/design-system";
  import { comboText } from "@/lib/keys";
  import { overviewSections } from "@/navigation/overview";
  import { alwaysInSidebar, pageId, pages } from "@/navigation/pages";
  import { platform } from "@/stores/platform.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { session } from "@/stores/session.svelte";
  import EditorRow from "./EditorRow.svelte";
  import OverviewEditor from "./OverviewEditor.svelte";
  import ReferenceRows from "./ReferenceRows.svelte";
  import ShortcutsEditor from "./ShortcutsEditor.svelte";
  import SidebarEditor from "./SidebarEditor.svelte";
  import { type Editor, shownSummary } from "./model";

  let { open = $bindable() }: { open: Editor | null } = $props();

  const search = $derived(preferences.bindings.find((binding) => binding.action.id === "search")?.combo ?? null);
  const hiddenPages = $derived(new Set(preferences.sidebar.hidden.filter((id) => !alwaysInSidebar.has(id))));
  const entries = $derived(shownSummary(pages.map(pageId), hiddenPages, "entry", "entries"));
  const parts = $derived(
    shownSummary(
      overviewSections.map((section) => section.id),
      new Set(preferences.dashboard.hidden),
      "part",
      "parts",
    ),
  );
</script>

<Section title="General">
  <EditorRow
    id="shortcuts"
    bind:open
    title="Keyboard shortcuts"
    summary={search ? `Search opens with ${comboText(search, platform.os)}` : "Search has no shortcut"}
    button="Change"
    label="Change keyboard shortcuts"
    warning={preferences.unreadable.includes("shortcuts")
      ? {
          title: "Your saved shortcuts could not be read",
          text: "The defaults are in use. What was saved is kept, in case a newer version of ClaudeCodeToys wrote it, until you change a shortcut here.",
        }
      : undefined}
  >
    <ShortcutsEditor />
  </EditorRow>
  <EditorRow
    id="sidebar"
    bind:open
    title="Sidebar"
    summary={entries}
    button="Choose"
    label="Choose sidebar entries"
    warning={preferences.unreadable.includes("sidebar")
      ? {
          title: "Your saved sidebar could not be read",
          text: "The default order is in use, with every page shown. What was saved is kept until you change the sidebar here.",
        }
      : undefined}
  >
    <SidebarEditor />
  </EditorRow>
  <EditorRow
    id="overview"
    bind:open
    title="Overview"
    summary={parts}
    button="Choose"
    label="Choose Overview parts"
    warning={preferences.unreadable.includes("dashboard")
      ? {
          title: "Your saved Overview layout could not be read",
          text: "The default order is in use, with every section shown. What was saved is kept until you change the Overview here.",
        }
      : undefined}
  >
    <OverviewEditor />
  </EditorRow>
  <Row title="Show advanced settings" description="Shows the rarely used settings on the Claude settings and Permissions pages.">
    {#snippet control()}
      <Switch aria-label="Show advanced settings" checked={session.advanced} onCheckedChange={(advanced) => session.setAdvanced(advanced)} />
    {/snippet}
  </Row>
  <ReferenceRows />
</Section>
