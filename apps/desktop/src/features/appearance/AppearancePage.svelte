<script lang="ts">
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import Settings from "@lucide/svelte/icons/settings";
  import { toast } from "svelte-sonner";
  import { Button, CopyButton, Page, Row, Section, Segmented } from "@/design-system";
  import { backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { welcome } from "@/stores/welcome.svelte";
  import { type Density, type ModePreference, type Motion, appearance } from "@/themes/appearance.svelte";
  import AboutData from "./AboutData.svelte";

  const info = useCommand("app_info", () => null, { staleTime: Infinity });

  const modeOptions: { value: ModePreference; label: string }[] = [
    { value: "system", label: "Match system" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];
  const densityOptions: { value: Density; label: string }[] = [
    { value: "comfortable", label: "Comfortable" },
    { value: "compact", label: "Compact" },
  ];
  const motionOptions: { value: Motion; label: string }[] = [
    { value: "full", label: "On" },
    { value: "reduced", label: "Reduced" },
  ];

  /** Opens the releases page in the browser; the address is shown if that fails, so it can be typed in. */
  function openReleases(url: string) {
    backend.call("open_external", { url }).catch(() => toast.error("The browser could not be opened.", { description: `The releases page is at ${url}` }));
  }
</script>

{#snippet releasesLink()}
  {#if info.data?.install.releasesUrl}
    {const url = $derived(info.data.install.releasesUrl)}
    <Button variant="outline" size="sm" onclick={() => openReleases(url)}>Releases page <ExternalLink /></Button>
  {/if}
{/snippet}

<Page title="Appearance" description="Change how ClaudeCodeToys looks. None of this affects Claude Code itself.">
  {#snippet actions()}
    <Button variant="ghost" size="sm" onclick={() => router.navigate("preferences")}><Settings /> Shortcuts and layout</Button>
  {/snippet}
  <Section title="Display">
    <Row title="Light or dark" description="Match system follows your operating system setting.">
      {#snippet control()}
        <Segmented label="Light or dark" value={appearance.settings.mode} options={modeOptions} onchange={(mode) => appearance.update({ mode })} />
      {/snippet}
    </Row>
    <Row title="Density" description="Compact fits more on screen by tightening spacing.">
      {#snippet control()}
        <Segmented label="Density" value={appearance.settings.density} options={densityOptions} onchange={(density) => appearance.update({ density })} />
      {/snippet}
    </Row>
    <Row title="Animation" description="Reduced keeps colour changes and removes movement. Your system setting for reduced motion is always respected.">
      {#snippet control()}
        <Segmented label="Animation" value={appearance.settings.motion} options={motionOptions} onchange={(motion) => appearance.update({ motion })} />
      {/snippet}
    </Row>
  </Section>

  <Section title="About">
    <Row title="ClaudeCodeToys" description="An independent toolbox for Claude Code. Not made, endorsed or supported by Anthropic. Claude and Claude Code are Anthropic's names.">
      {#snippet control()}
        <span class="text-fg-muted font-mono text-xs tabular-nums">{info.data?.version ?? "…"}</span>
      {/snippet}
    </Row>
    {#if info.data}
      <Row title="Installed from" description="How this copy of ClaudeCodeToys came onto this computer.">
        {#snippet control()}
          <span class="text-fg-muted text-xs">{info.data.install.label}</span>
        {/snippet}
      </Row>
      <Row title="Updates" description={info.data.install.updateNote} control={info.data.install.releasesUrl ? releasesLink : undefined} />
      <AboutData />
      <Row title="Logs" description="Useful when reporting a problem. Logs never contain file contents or secrets.">
        {#snippet meta()}
          <code class="text-fg-muted text-xs break-all">{info.data.logDir}</code>
        {/snippet}
        {#snippet control()}
          <CopyButton text={info.data.logDir} ariaLabel="Copy the log folder path" />
        {/snippet}
      </Row>
      <Row title="Welcome" description="The short introduction shown the first time the app runs.">
        {#snippet control()}
          <Button variant="outline" size="sm" onclick={() => welcome.show()}>Show it again</Button>
        {/snippet}
      </Row>
      {#if info.data.debugBuild}
        <Row title="Connection" description="How this window reaches the backend. Development builds only.">
          {#snippet control()}
            <span class="text-fg-muted font-mono text-xs">{backend.kind}</span>
          {/snippet}
        </Row>
      {/if}
    {/if}
  </Section>
</Page>
