<script lang="ts">
  import { setGame } from "./lib/game.svelte";
  import { onMount } from "svelte";
  import Start from "./screens/Start.svelte";
  import Workspace from "./screens/Workspace.svelte";
  import { appStatus, isReady, type Status } from "./lib/backend";
  import { enableSfx } from "./lib/sfx";
  import { forgetAll } from "morphe/cache.svelte";
  import { clearEnums } from "./lib/tables";
  import UpdateDialog from "./lib/UpdateDialog.svelte";
  import { checkForUpdate } from "./lib/updater.svelte";

  let status = $state<Status | null>(null);
  // "view" is the game as it is, read only; "project" edits a mod.
  let screen = $state<"start" | "view" | "project">("start");

  function update(next: Status) {
    // A new game or project: nothing cached still holds.
    if (status && (status.pair !== next.pair || status.rom !== next.rom || status.project?.root !== next.project?.root)) {
      forgetAll();
      clearEnums();
    }
    setGame(next);
    status = next;
    enableSfx(isReady(next));
  }

  // Something is open that a restart would close: a game or project, a
  // dialog, or work the start screen is doing.
  let startBusy = $state(false);
  const working = () => screen !== "start" || startBusy;

  let failure = $state<string | null>(null);

  onMount(async () => {
    try {
      update(await appStatus());
    } catch (e) {
      failure = String(e);
    }
    checkForUpdate(working);
  });
</script>

{#if status === null}
  <div class="loading" class:muted={!failure} class:bad={!!failure}>{failure ?? "Loading..."}</div>
{:else if screen === "start"}
  <Start
    {status}
    bind:working={startBusy}
    onCheckUpdate={() => checkForUpdate(working, true)}
    onStatus={update}
    onView={() => (screen = "view")}
    onProject={(s) => {
      update(s);
      screen = "project";
    }}
  />
{:else}
  <Workspace
    {status}
    readOnly={screen === "view"}
    onStatus={update}
    onHome={() => (screen = "start")}
  />
{/if}

<UpdateDialog />

<style>
  .loading {
    display: grid;
    place-items: center;
    height: 100%;
  }
</style>
