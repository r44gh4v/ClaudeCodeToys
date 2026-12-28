<script lang="ts">
  import { tick } from "svelte";
  import { Page } from "@/design-system";
  import { router } from "@/navigation/router.svelte";
  import AboutSection from "./AboutSection.svelte";
  import AppearanceSection from "./AppearanceSection.svelte";
  import DataSection from "./DataSection.svelte";
  import GeneralSection from "./GeneralSection.svelte";
  import { type Editor, placeOf } from "./model";

  /** The editor that is open under its row in General. One at a time keeps the page short. */
  let open = $state<Editor | null>(null);

  // `#/app?section=overview` opens the page at that part, with its editor open.
  $effect(() => {
    const place = placeOf(router.location.query.section);
    if (!place) return;
    if (place.editor) open = place.editor;
    void tick().then(() => {
      const target = document.getElementById(place.id);
      target?.scrollIntoView({ block: "start" });
      // Keyboard and screen reader users carry on reading from there.
      target?.focus({ preventScroll: true });
    });
  });
</script>

<Page title="Settings" description="How ClaudeCodeToys looks and works. Nothing here changes Claude Code.">
  <div id="settings-appearance" tabindex="-1" class="scroll-mt-20 outline-none">
    <AppearanceSection />
  </div>
  <div id="settings-general" tabindex="-1" class="scroll-mt-20 outline-none">
    <GeneralSection bind:open />
  </div>
  <div id="settings-data" tabindex="-1" class="scroll-mt-20 outline-none">
    <DataSection />
  </div>
  <div id="settings-about" tabindex="-1" class="scroll-mt-20 outline-none">
    <AboutSection />
  </div>
</Page>
