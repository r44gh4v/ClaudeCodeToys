<script lang="ts">
  import { Row, Section, Segmented, Select, SelectContent, SelectItem, SelectTrigger, Switch } from "@/design-system";
  import { type Density, type Face, type ModePreference, appearance } from "@/themes/appearance.svelte";

  const modes: { value: ModePreference; label: string; title?: string }[] = [
    { value: "system", label: "System", title: "Follow your operating system's setting" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];
  const densities: { value: Density; label: string; title?: string }[] = [
    { value: "comfortable", label: "Comfortable" },
    { value: "compact", label: "Compact", title: "Fits more on the screen" },
  ];
  const faces: { value: Face; label: string }[] = [
    { value: "geist", label: "Geist" },
    { value: "system", label: "System" },
  ];
</script>

<Section title="Appearance">
  <Row title="Light or dark">
    {#snippet control()}
      <Segmented label="Light or dark" value={appearance.settings.mode} options={modes} onchange={(mode) => appearance.update({ mode })} />
    {/snippet}
  </Row>
  <Row title="Spacing">
    {#snippet control()}
      <Segmented label="Spacing" value={appearance.settings.density} options={densities} onchange={(density) => appearance.update({ density })} />
    {/snippet}
  </Row>
  <Row title="Typeface">
    {#snippet control()}
      <Select type="single" value={appearance.settings.face} onValueChange={(face) => appearance.update({ face: face as Face })}>
        <SelectTrigger aria-label="Typeface" class="w-field">{faces.find((face) => face.value === appearance.settings.face)?.label}</SelectTrigger>
        <SelectContent>
          {#each faces as face (face.value)}
            <SelectItem value={face.value} label={face.label}>{face.label}</SelectItem>
          {/each}
        </SelectContent>
      </Select>
    {/snippet}
  </Row>
  <Row title="Less movement" description="Your system's own setting is always respected.">
    {#snippet control()}
      <Switch aria-label="Less movement" checked={appearance.settings.motion === "reduced"} onCheckedChange={(less) => appearance.update({ motion: less ? "reduced" : "full" })} />
    {/snippet}
  </Row>
</Section>
