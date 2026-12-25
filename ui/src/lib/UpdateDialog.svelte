<script lang="ts">
  // The update in progress, and the question before it when something is
  // open. It covers the window: nothing can be edited while kenon is replaced.
  import { installUpdate, updateLater, updates } from "./updater.svelte";

  let dialog = $state<HTMLDialogElement | null>(null);
  const s = $derived(updates.state);
  const shown = $derived(s.kind === "ask" || s.kind === "downloading" || s.kind === "installing");
  const percent = $derived(s.kind === "downloading" && s.total ? Math.min(100, Math.round((s.done / s.total) * 100)) : null);

  $effect(() => {
    if (!dialog) return;
    if (shown && !dialog.open) dialog.showModal();
    else if (!shown && dialog.open) dialog.close();
  });
  function onCancel(e: Event) {
    e.preventDefault();
    if (s.kind === "ask") updateLater();
  }
</script>

<dialog bind:this={dialog} class="window" oncancel={onCancel} aria-labelledby="update-title">
  {#if s.kind === "ask"}
    <h2 id="update-title">kenon {s.version} is available</h2>
    <p>Updating restarts kenon. Unsaved edits are lost.</p>
    <div class="actions">
      <button onclick={updateLater}>Later</button>
      <button class="primary" onclick={installUpdate}>Update and restart</button>
    </div>
  {:else if s.kind === "downloading" || s.kind === "installing"}
    <h2 id="update-title">Updating kenon</h2>
    <p class="muted">{s.kind === "downloading" ? "Downloading" : "Installing"} version {s.version}</p>
    <div class="bar"><div class="fill" class:moving={percent === null} style:width="{percent ?? 30}%"></div></div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(26rem, calc(100vw - 2rem));
    padding: 1.25rem 1.4rem;
    color: inherit;
  }
  h2 {
    margin: 0 0 0.5rem;
  }
  p {
    margin: 0 0 1rem;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
  .bar {
    height: 0.5rem;
    overflow: hidden;
    border-radius: 0.25rem;
    background: var(--panel-3);
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.15s;
  }
  .moving {
    animation: slide 1.2s ease-in-out infinite alternate;
  }
  @keyframes slide {
    to {
      transform: translateX(233%);
    }
  }
</style>
