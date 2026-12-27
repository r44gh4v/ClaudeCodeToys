<script lang="ts">
  import Palette from "@lucide/svelte/icons/palette";
  import { tick } from "svelte";
  import { Button, Page } from "@/design-system";
  import { router } from "@/navigation/router.svelte";
  import OverviewSection from "./OverviewSection.svelte";
  import ReferenceSection from "./ReferenceSection.svelte";
  import ShortcutsSection from "./ShortcutsSection.svelte";
  import SidebarSection from "./SidebarSection.svelte";
  import TransferSection from "./TransferSection.svelte";

  // The page is this list. A new section is one component and one line
  // here; it then appears in the page and in the links at the top.
  const sections = [
    { id: "shortcuts", title: "Keyboard shortcuts", component: ShortcutsSection },
    { id: "sidebar", title: "Sidebar", component: SidebarSection },
    { id: "overview", title: "Overview", component: OverviewSection },
    { id: "transfer", title: "Export and import", component: TransferSection },
    { id: "reference", title: "Reference information", component: ReferenceSection },
  ];

  function reveal(id: string, focus: boolean) {
    const target = document.getElementById(`preferences-${id}`);
    target?.scrollIntoView({ block: "start" });
    // Keyboard and screen reader users carry on reading from the section.
    if (focus) target?.focus({ preventScroll: true });
  }

  // `#/preferences?section=overview` opens the page at that section.
  $effect(() => {
    const wanted = router.location.query.section;
    if (wanted) void tick().then(() => reveal(wanted, false));
  });
</script>

<Page title="Preferences" description="Make ClaudeCodeToys work your way: its keyboard shortcuts, and what the sidebar and the Overview show. None of this changes Claude Code.">
  {#snippet actions()}
    <Button variant="ghost" size="sm" onclick={() => router.navigate("appearance")}><Palette /> Theme and colours</Button>
  {/snippet}
  {#snippet toolbar()}
    <nav aria-label="Parts of this page" class="-ml-2.5 flex flex-wrap gap-1">
      {#each sections as section (section.id)}
        <Button
          variant="ghost"
          size="sm"
          onclick={() => {
            router.replaceQuery({ section: section.id });
            reveal(section.id, true);
          }}
        >
          {section.title}
        </Button>
      {/each}
    </nav>
  {/snippet}

  {#each sections as section (section.id)}
    <div id={`preferences-${section.id}`} tabindex="-1" class="scroll-mt-6 outline-none">
      <section.component />
    </div>
  {/each}
</Page>
