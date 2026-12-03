import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

// Which eidos launch is the latest: the move preview or Test in game. Both
// report a refusal through the same `preview-ended` event (one eidos at a
// time, app run_eidos), so each screen shows only its own.
export const lastRun: { kind: "preview" | "test" | null } = { kind: null };

/// Runs a command that starts eidos. When the launcher has none, asks for
/// the program and runs the command again. False when that was cancelled.
export async function startEidos(command: string, args?: Record<string, unknown>): Promise<boolean> {
  try {
    await invoke(command, args);
    return true;
  } catch (e) {
    if (e !== "eidos not found") throw e;
  }
  const windows = navigator.userAgent.includes("Windows");
  const path = await open({
    title: "Locate eidos",
    filters: windows ? [{ name: "eidos", extensions: ["exe"] }] : undefined,
  });
  if (path === null) return false;
  await invoke("locate_eidos", { path });
  await invoke(command, args);
  return true;
}
