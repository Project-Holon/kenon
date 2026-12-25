// kenon's own updates (docs/updates.md), as in the eidos launcher.
//
// On start kenon asks the newest release's latest.json for a newer version,
// downloads it, checks its signature, installs it and starts again. With
// anything open it asks first. A failure is one line on the start screen and
// kenon goes on as it is. A version that failed twice is not tried on start
// for a day; Check now still tries it.

import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

const AUTO_KEY = "kenon.autoUpdate";
const FAIL_KEY = "kenon.updateFailures";
// GitHub's download host can take 20 s or more to answer a first request.
const CHECK_TIMEOUT_MS = 60000;
const RETRY_AFTER_MS = 24 * 60 * 60 * 1000;

export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "current" }
  // Found, and waiting for an answer: something is open.
  | { kind: "ask"; version: string }
  // Found, put off until the next start.
  | { kind: "later"; version: string }
  // Found, to be downloaded by hand.
  | { kind: "link"; version: string }
  | { kind: "downloading"; version: string; done: number; total: number | null }
  | { kind: "installing"; version: string }
  | { kind: "failed"; message: string; detail: string };

export const updates = $state<{ state: UpdateState; version: string; mode: "self" | "link" | "off" }>({
  state: { kind: "idle" },
  version: "",
  mode: "off",
});

let found: Update | null = null;

type Failures = { version: string; count: number; at: number };

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function store(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // Not kept: every start tries again.
  }
}
function failures(): Failures | null {
  try {
    return JSON.parse(stored(FAIL_KEY) ?? "null");
  } catch {
    return null;
  }
}
function noteFailure(version: string) {
  const f = failures();
  store(FAIL_KEY, JSON.stringify({ version, count: f?.version === version ? f.count + 1 : 1, at: Date.now() }));
}

export const autoUpdate = () => stored(AUTO_KEY) !== "off";
export const setAutoUpdate = (on: boolean) => store(AUTO_KEY, on ? null : "off");

const text = (e: unknown) => (e instanceof Error ? e.message : String(e));

/// Downloads and installs the version that was found, and starts it.
export async function installUpdate(): Promise<void> {
  const update = found;
  if (!update) return;
  updates.state = { kind: "downloading", version: update.version, done: 0, total: null };
  try {
    await update.downloadAndInstall((ev) => {
      const s = updates.state;
      if (s.kind !== "downloading") return;
      if (ev.event === "Started") s.total = ev.data.contentLength ?? null;
      else if (ev.event === "Progress") s.done += ev.data.chunkLength;
      else if (ev.event === "Finished") updates.state = { kind: "installing", version: update.version };
    });
    store(FAIL_KEY, null);
    await relaunch();
  } catch (e) {
    noteFailure(update.version);
    updates.state = { kind: "failed", message: `Update to ${update.version} failed.`, detail: text(e) };
  }
}

export function updateLater() {
  if (found) updates.state = { kind: "later", version: found.version };
}

/// Looks for a newer kenon. `working` says whether something is open that a
/// restart would close. `manual` is the Check now button: it ignores the
/// automatic setting and the failure pause.
export async function checkForUpdate(working: () => boolean, manual = false): Promise<void> {
  if (updates.version === "") {
    updates.version = await getVersion().catch(() => "");
    updates.mode = await invoke<typeof updates.mode>("update_mode").catch(() => "off" as const);
  }
  if (updates.mode === "off" || (!manual && !autoUpdate())) return;
  updates.state = { kind: "checking" };
  try {
    found = await check({ timeout: CHECK_TIMEOUT_MS });
  } catch (e) {
    updates.state = { kind: "failed", message: "Could not check for updates.", detail: text(e) };
    return;
  }
  if (!found) {
    updates.state = { kind: "current" };
    return;
  }
  const version = found.version;
  if (updates.mode === "link") {
    updates.state = { kind: "link", version };
    return;
  }
  const f = failures();
  if (!manual && f && f.version === version && f.count >= 2 && Date.now() - f.at < RETRY_AFTER_MS) {
    updates.state = { kind: "failed", message: `Update to ${version} failed twice. Check now tries it again.`, detail: "" };
    return;
  }
  if (working()) updates.state = { kind: "ask", version };
  else await installUpdate();
}
