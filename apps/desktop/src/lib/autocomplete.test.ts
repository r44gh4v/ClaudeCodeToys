/**
 * Fields for addresses, commands, headers and values ask the web view not to
 * remember what is typed, which can hold a key.
 */
const sources = import.meta.glob(
  [
    "../features/mcp/McpPage.svelte",
    "../features/hooks/HooksPage.svelte",
    "../features/statusline/StatusLinePage.svelte",
    "../components/value/InlineValue.svelte",
    "../components/value/ComplexValue.svelte",
    "../design-system/components/KeyValueList.svelte",
  ],
  { eager: true, query: "?raw", import: "default" },
) as Record<string, string>;

it("covers every text field that can hold a credential", () => {
  expect(Object.keys(sources)).toHaveLength(6);
  for (const [file, source] of Object.entries(sources)) {
    // A tag ends at a `>` that is not the arrow of a handler.
    for (const [tag] of source.matchAll(/<(Input|Textarea)\s(?:=>|[^>])*>/g)) {
      if (/type="(search|number)"/.test(tag)) continue;
      expect(tag, `${file}: ${tag}`).toContain('autocomplete="off"');
    }
  }
});
