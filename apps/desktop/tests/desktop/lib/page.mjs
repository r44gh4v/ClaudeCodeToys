// What runs inside the app's page: finding things the way a person names them,
// and collecting errors. The same code serves every system.

export function install() {
  if (window.__trial) return;
  const errors = [];
  window.addEventListener("error", (event) => errors.push(`error: ${event.message}`));
  window.addEventListener("unhandledrejection", (event) => errors.push(`rejection: ${event.reason?.message ?? event.reason}`));
  const consoleError = console.error.bind(console);
  console.error = (...parts) => {
    errors.push(`console: ${parts.map(String).join(" ")}`);
    consoleError(...parts);
  };

  const roles = {
    link: "a[href]",
    button: "button, [role=button], input[type=button], input[type=submit]",
    textbox: "input:not([type=checkbox], [type=radio], [type=number], [type=search], [type=file], [type=hidden]), textarea, [role=textbox]",
    searchbox: "input[type=search], [role=searchbox]",
    spinbutton: "input[type=number]",
    switch: "[role=switch]",
    combobox: "[role=combobox]",
    radio: "[role=radio], input[type=radio]",
    checkbox: "[role=checkbox], input[type=checkbox]",
    heading: "h1, h2, h3, h4",
    heading1: "h1",
    dialog: "[role=dialog]",
    alertdialog: "[role=alertdialog]",
    navigation: "nav, [role=navigation]",
    menuitem: "[role=menuitem]",
    alert: "[role=alert]",
    log: "[role=log]",
    list: "ul, ol, [role=list]",
    main: "main",
  };
  const clean = (text) => (text ?? "").replace(/\s+/g, " ").trim();
  const nameOf = (element) => {
    const labelled = element.getAttribute("aria-labelledby");
    if (labelled) return clean(labelled.split(" ").map((id) => document.getElementById(id)?.textContent).join(" "));
    if (element.getAttribute("aria-label")) return clean(element.getAttribute("aria-label"));
    const label = element.labels?.[0];
    if (label) return clean(label.textContent);
    if (element.matches("input, textarea, select, main, nav, ul, ol")) return clean(element.getAttribute("title") ?? element.getAttribute("placeholder"));
    return clean(element.textContent) || clean(element.getAttribute("title"));
  };
  const visible = (element) => element.getClientRects().length > 0 && getComputedStyle(element).visibility !== "hidden";

  /** `steps` narrows from the outside in: [{ role, name, match, flags }]. */
  const find = (steps) => {
    let scopes = [document];
    for (const { role, name, match, flags } of steps) {
      const pattern = match ? new RegExp(match, flags) : null;
      scopes = scopes.flatMap((scope) =>
        [...scope.querySelectorAll(roles[role] ?? role)].filter((element) => {
          if (!visible(element)) return false;
          const own = nameOf(element);
          return pattern ? pattern.test(own) : name === undefined || own === name;
        }),
      );
    }
    return scopes;
  };

  let marks = 0;
  window.__trial = {
    errors,
    find,
    /** Marks the first match so that the driver can click or type into it. */
    mark(steps) {
      const element = find(steps)[0];
      if (!element || element.disabled) return null;
      element.dataset.trial ||= String(++marks);
      return `[data-trial="${element.dataset.trial}"]`;
    },
    count: (steps) => find(steps).length,
    text: (steps) => find(steps)[0]?.textContent ?? null,
    value: (steps) => find(steps)[0]?.value ?? null,
    attribute: (steps, attribute) => find(steps)[0]?.getAttribute(attribute) ?? null,
    names: (steps) => find(steps).map(nameOf),
    focused: () =>
      document.activeElement
        ? { name: nameOf(document.activeElement), tag: document.activeElement.tagName, role: document.activeElement.getAttribute("role") }
        : null,
  };
}
