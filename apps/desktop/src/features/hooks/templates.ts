/**
 * Ready-made hooks. Each is one command, shown in full before it is added,
 * written for the system it will run on.
 */
import type { EnvironmentInfo, JsonValue } from "@/lib/ipc";

export interface HookTemplate {
  id: "notify" | "format";
  name: string;
  description: string;
  /** What must be installed for it to do anything. */
  needs: string;
  event: string;
  matcher: string;
  command: string;
  timeout: number;
}

export type Platform = "windows" | "macos" | "linux" | "wsl";

export function platformOf(environment: Pick<EnvironmentInfo, "kind" | "os">): Platform {
  return environment.kind === "wsl" ? "wsl" : environment.os;
}

const MESSAGE = "Claude Code needs your attention";

// Windows programs are reachable from WSL, so both make the same sound.
const SOUND = "powershell.exe -NoProfile -Command '[System.Media.SystemSounds]::Asterisk.Play(); Start-Sleep -Seconds 1'";

function notify(platform: Platform): HookTemplate {
  const base = { id: "notify" as const, event: "Notification", matcher: "", timeout: 15 };
  switch (platform) {
    case "macos":
      return { ...base, name: "Show a notification", description: "Shows a notification when Claude Code is waiting for you.", needs: "Needs nothing extra.", command: `osascript -e 'display notification "${MESSAGE}" with title "Claude Code"'` };
    case "linux":
      return { ...base, name: "Show a notification", description: "Shows a notification when Claude Code is waiting for you.", needs: "Needs the notify-send program, which most desktops have.", command: `notify-send 'Claude Code' '${MESSAGE}'` };
    case "windows":
      return { ...base, name: "Play a sound", description: "Plays the Windows alert sound when Claude Code is waiting for you.", needs: "Needs nothing extra.", command: SOUND };
    case "wsl":
      return { ...base, name: "Play a sound", description: "Plays the Windows alert sound when Claude Code is waiting for you.", needs: "Needs Windows programs to run from WSL, which is on unless you turned it off.", command: SOUND };
  }
}

// One script for every system. It is given to node in single quotes and uses
// backticks inside, which neither a Unix shell nor PowerShell reads. Prettier 3
// keeps its program under `bin`, Prettier 2 at the top of the package.
const FORMAT =
  "node -e 'const fs=require(`fs`),path=require(`path`),dir=process.env.CLAUDE_PROJECT_DIR||process.cwd(),file=JSON.parse(fs.readFileSync(0)).tool_input.file_path,prettier=[`bin/prettier.cjs`,`bin-prettier.js`].map(p=>path.join(dir,`node_modules`,`prettier`,p)).find(p=>fs.existsSync(p));if(file&&prettier)require(`child_process`).execFileSync(process.execPath,[prettier,`--write`,`--ignore-unknown`,file],{cwd:dir,stdio:`inherit`})'";

export function templatesFor(platform: Platform): HookTemplate[] {
  return [
    notify(platform),
    {
      id: "format",
      name: "Format files after Claude edits them",
      description: "Runs Prettier on each file Claude Code writes or changes. It does nothing in a project that has no Prettier installed.",
      needs: "Needs Node.js, and Prettier installed in the project.",
      event: "PostToolUse",
      matcher: "Edit|Write",
      command: FORMAT,
      timeout: 60,
    },
  ];
}

/** The template shaped like the `hooks` setting. */
export function hooksFor(template: HookTemplate): JsonValue {
  const handler = { type: "command", command: template.command, timeout: template.timeout };
  const group: Record<string, JsonValue> = { hooks: [handler] };
  if (template.matcher) group.matcher = template.matcher;
  return { [template.event]: [group] };
}
