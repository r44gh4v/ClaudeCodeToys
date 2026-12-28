<script lang="ts">
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import { toast } from "svelte-sonner";
  import { Button, CopyButton, Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, Row, Section } from "@/design-system";
  import { backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { welcome } from "@/stores/welcome.svelte";
  import { issuesUrl } from "./model";
  import PathText from "./PathText.svelte";

  const info = useCommand("app_info", () => null, { staleTime: Infinity });
  const licenses = useCommand("app_licenses", () => null, { staleTime: Infinity });

  let licensing = $state(false);

  /** Opens a page in the browser; the address is shown if that fails, so it can be typed in. */
  function openPage(url: string, what: string) {
    backend.call("open_external", { url }).catch(() => toast.error("The browser could not be opened.", { description: `${what} is at ${url}` }));
  }
</script>

{#snippet releasesLink()}
  {#if info.data?.install.releasesUrl}
    {const url = $derived(info.data.install.releasesUrl)}
    <Button variant="outline" onclick={() => openPage(url, "The releases page")}>Releases page <ExternalLink /></Button>
  {/if}
{/snippet}

<Section title="About">
  <Row
    title={info.data ? `ClaudeCodeToys ${info.data.version}` : "ClaudeCodeToys"}
    description="An independent toolbox for Claude Code. Not made, endorsed or supported by Anthropic. Claude and Claude Code are Anthropic's names."
  />
  {#if info.data}
    <Row title="Installed from" description="How this copy of ClaudeCodeToys came onto this computer.">
      {#snippet control()}
        <span class="text-fg-muted text-xs">{info.data.install.label}</span>
      {/snippet}
    </Row>
    <Row title="Updates" description={info.data.install.updateNote} control={info.data.install.releasesUrl ? releasesLink : undefined} />
  {/if}
  {#if licenses.data}
    {const texts = $derived(licenses.data)}
    <Row title="Licences and privacy" description="The licence of ClaudeCodeToys and of what it is built from, and what it keeps and sends.">
      {#snippet control()}
        <Button variant="outline" onclick={() => (licensing = true)}>Show licences</Button>
        <Button variant="outline" onclick={() => openPage(texts.privacyUrl, "The page")}>Privacy <ExternalLink /></Button>
      {/snippet}
    </Row>
    <Row title="Report a problem" description="Nothing is sent from here: you write it yourself on the project's page.">
      {#snippet control()}
        <Button variant="outline" onclick={() => openPage(issuesUrl(texts.privacyUrl), "The page")}>Open GitHub <ExternalLink /></Button>
      {/snippet}
    </Row>
  {/if}
  {#if info.data}
    <Row title="Logs" description="Useful when reporting a problem. Logs never contain file contents or secrets.">
      {#snippet meta()}
        <PathText path={info.data.logDir} class="text-fg-muted text-xs" />
      {/snippet}
      {#snippet control()}
        <CopyButton text={info.data.logDir} ariaLabel="Copy the log folder path" />
      {/snippet}
    </Row>
    <Row title="Welcome" description="The short introduction shown the first time the app runs.">
      {#snippet control()}
        <Button variant="outline" onclick={() => welcome.show()}>Show it again</Button>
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

{#if licenses.data}
  {const texts = $derived(licenses.data)}
  <Dialog open={licensing} onOpenChange={(open) => (licensing = open)}>
    <DialogContent class="sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>Licences</DialogTitle>
        <DialogDescription>
          {texts.thirdParty ? "ClaudeCodeToys, then the third-party code it includes." : "This copy was not built for release, so it does not carry the third-party licence texts."}
        </DialogDescription>
      </DialogHeader>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <pre tabindex="0" aria-label="Licence texts" class="bg-sunken rounded-control text-fg-muted max-h-[60vh] overflow-auto border-[length:var(--border-w)] px-4 py-3 font-mono text-xs whitespace-pre-wrap">{[texts.notice, texts.license, texts.thirdParty].filter(Boolean).join("\n\n")}</pre>
    </DialogContent>
  </Dialog>
{/if}
