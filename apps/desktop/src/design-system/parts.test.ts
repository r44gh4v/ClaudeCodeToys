import { cleanup, fireEvent, render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { createRawSnippet } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import Card from "./components/Card.svelte";
import Chip from "./components/Chip.svelte";
import CodeText from "./components/CodeText.svelte";
import DetailList from "./components/DetailList.svelte";
import ListDetail from "./components/ListDetail.svelte";
import Row from "./components/Row.svelte";
import RowMenu from "./components/RowMenu.svelte";
import Section from "./components/Section.svelte";
import { scopeSentence } from "./scope";

afterEach(cleanup);

/** Fixed markup standing for what a page would put there. */
const markup = (html: string) => createRawSnippet(() => ({ render: () => html }));

describe("Row", () => {
  it("opens its details from the title, which says whether they are open", async () => {
    const onopenchange = vi.fn();
    render(Row, { title: "Model", description: "Used unless you choose another.", details: markup("<p>More about it</p>"), onopenchange });
    const title = screen.getByRole("button", { name: "Model" });
    expect(title).toHaveAttribute("aria-expanded", "false");
    expect(title).not.toHaveAttribute("aria-controls");
    expect(screen.queryByText("More about it")).toBeNull();

    await fireEvent.click(title);
    expect(title).toHaveAttribute("aria-expanded", "true");
    expect(document.getElementById(title.getAttribute("aria-controls")!)).toHaveTextContent("More about it");
    expect(onopenchange).toHaveBeenLastCalledWith(true);

    // The words and the arrow do it for the pointer. The arrow is nothing to a screen reader or the Tab key.
    await fireEvent.click(screen.getByText("Used unless you choose another."));
    expect(title).toHaveAttribute("aria-expanded", "false");
    const arrow = document.querySelector("[data-row-arrow]")!;
    expect(arrow).toHaveAttribute("aria-hidden", "true");
    expect(arrow.matches("button, a, [tabindex]")).toBe(false);
    await fireEvent.click(arrow);
    expect(title).toHaveAttribute("aria-expanded", "true");
  });

  it("keeps its control outside the button, and pressing it opens nothing", async () => {
    render(Row, { title: "Verbose", details: markup("<p>More</p>"), control: markup('<button type="button">Turn on</button>') });
    const control = screen.getByRole("button", { name: "Turn on" });
    await fireEvent.click(control);
    expect(screen.getByRole("button", { name: "Verbose" })).toHaveAttribute("aria-expanded", "false");
  });

  it("is one link where it leads somewhere", () => {
    render(Row, { title: "Skills", href: "#/skills" });
    expect(screen.getByRole("link", { name: "Skills" })).toHaveAttribute("href", "#/skills");
    expect(screen.getByRole("link")).not.toHaveAttribute("aria-current");
    expect(screen.queryByRole("button")).toBeNull();
    cleanup();
    render(Row, { title: "Research", href: "#/profiles?id=2", current: true });
    expect(screen.getByRole("link", { name: "Research" })).toHaveAttribute("aria-current", "true");
  });
});

describe("Row that needs a look", () => {
  it("says its mark in words and shows technical names without their backquotes", () => {
    render(Row, { title: "The allow rule `Bash` is very broad", description: "It covers every `Bash` command.", mark: "warning", backquoted: true });
    const row = document.querySelector("[data-row]")!;
    expect(row).toHaveTextContent("Warning: The allow rule Bash is very broad");
    expect(row.textContent).not.toContain("`");
    expect([...row.querySelectorAll("code")].map((name) => name.textContent)).toEqual(["Bash", "Bash"]);
    expect(row.querySelector("[data-dot]")).toHaveAttribute("aria-hidden", "true");
  });

  it("leaves backquotes of a title the person wrote", () => {
    render(Row, { title: "Run `date` first" });
    expect(screen.getByText("Run `date` first")).toBeInTheDocument();
  });
});

describe("RowMenu", () => {
  it("names its button, keeps what removes last and says why an item cannot be chosen", async () => {
    const user = userEvent.setup();
    const change = vi.fn();
    const remove = vi.fn();
    const save = vi.fn();
    render(RowMenu, {
      label: "More for this rule",
      items: [
        { label: "Remove", onselect: remove, danger: true },
        { label: "Change", onselect: change },
        { label: "Export", onselect: save, unavailable: "Choose a project first." },
      ],
    });
    const button = screen.getByRole("button", { name: "More for this rule" });
    button.focus();
    await user.keyboard("{Enter}");
    // Nothing has a size here, so the menu counts as not placed yet and therefore as hidden.
    const menu = await screen.findByRole("menu", { hidden: true });
    const items = within(menu).getAllByRole("menuitem", { hidden: true });
    expect(items.map((item) => item.textContent!.replace(/\s+/g, " ").trim())).toEqual(["Change", "Export Choose a project first.", "Remove"]);

    const unavailable = items[1]!;
    expect(unavailable).toHaveAttribute("aria-disabled", "true");
    unavailable.focus();
    await user.keyboard("{Enter}");
    expect(save).not.toHaveBeenCalled();
    expect(screen.getByRole("menu", { hidden: true })).toBeInTheDocument();

    items[0]!.focus();
    await user.keyboard("{Enter}");
    await vi.waitFor(() => expect(change).toHaveBeenCalledOnce());
    // What the item opens can give the focus back to the button.
    expect(document.activeElement).toBe(button);
    expect(remove).not.toHaveBeenCalled();
  });
});

describe("Chip", () => {
  it("is a dot and a word, with a second line or a spinner where asked", () => {
    render(Chip, { tone: "success", sub: "5 minutes ago", children: markup("<span>Connected</span>") });
    expect(screen.getByText("Connected")).toBeInTheDocument();
    expect(screen.getByText("5 minutes ago")).toBeInTheDocument();
    expect(document.querySelector("[data-dot]")).toHaveAttribute("aria-hidden", "true");
    cleanup();
    render(Chip, { busy: true, children: markup("<span>Checking</span>") });
    expect(document.querySelector("[data-spinner]")).toHaveAttribute("aria-hidden", "true");
    expect(document.querySelector("[data-dot]")).toBeNull();
  });
});

describe("CodeText", () => {
  it("sets backquoted names as code and keeps a lone backquote", () => {
    const { container } = render(CodeText, { text: "The allow rule `Bash` covers `rm` and ` more" });
    expect(container.textContent).toBe("The allow rule Bash covers rm and ` more");
    expect([...container.querySelectorAll("code")].map((code) => code.textContent)).toEqual(["Bash", "rm"]);
  });
});

describe("Section, Card and DetailList", () => {
  it("puts the count beside the title, in the heading", () => {
    render(Section, { title: "Blocked", count: 3, children: markup("<p>rows</p>") });
    expect(screen.getByRole("heading", { level: 2 }).textContent!.replace(/\s+/g, " ").trim()).toBe("Blocked 3");
  });

  it("holds a form, and names with their values with the actions under them", () => {
    render(Card, { children: markup("<form>form</form>") });
    expect(document.querySelector("[data-card]")).toHaveTextContent("form");
    cleanup();
    render(DetailList, { children: markup("<div><dt>Status</dt><dd>Connected</dd></div>"), actions: markup('<button type="button">Edit</button>') });
    expect(screen.getByRole("term")).toHaveTextContent("Status");
    expect(screen.getByRole("definition")).toHaveTextContent("Connected");
    expect(screen.getByRole("button", { name: "Edit" }).closest("[data-detail-actions]")).not.toBeNull();
  });
});

describe("ListDetail", () => {
  const at = (wide: boolean) =>
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: wide, media: query, addEventListener: () => {}, removeEventListener: () => {} }));
  afterEach(() => vi.unstubAllGlobals());

  it("shows both where there is room, and one with a way back where there is not", async () => {
    const onback = vi.fn();
    const props = { backLabel: "All profiles", onback, list: markup("<p>the list</p>"), detail: markup("<p>the editor</p>") };

    // The answer is kept from the first question on, so the narrow window comes first and alone.
    at(false);
    const { rerender } = render(ListDetail, { ...props, chosen: false });
    expect(screen.getByText("the list").parentElement).not.toHaveAttribute("hidden");
    expect(screen.queryByText("the editor")).toBeNull();
    expect(screen.queryByRole("button", { name: "All profiles" })).toBeNull();

    await rerender({ ...props, chosen: true });
    expect(screen.getByText("the list").parentElement).toHaveAttribute("hidden");
    const back = screen.getByRole("button", { name: "All profiles" });
    await vi.waitFor(() => expect(document.activeElement).toBe(back));
    await fireEvent.click(back);
    expect(onback).toHaveBeenCalledOnce();
  });
});

describe("scopeSentence", () => {
  it("says whose settings a level is, with the project by name", () => {
    expect(scopeSentence("user", "app")).toBe("you, in every project");
    expect(scopeSentence("project", "app")).toBe("everyone on app");
    expect(scopeSentence("local", "app")).toBe("you, in app only");
    expect(scopeSentence("local")).toBe("you, in a project only");
    expect(scopeSentence("managed")).toBe("your organisation");
    expect(scopeSentence("effective")).toBe("what applies now");
  });
});
