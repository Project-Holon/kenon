<script lang="ts">
  // The picture a terrain holds behind the battle: the game's effect
  // pictures or a PNG of the modder's own, still or moving
  // (core/src/effect_pictures.rs).
  import { open as openFile } from "@tauri-apps/plugin-dialog";
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "morphe/menu.svelte";
  import { asset } from "./backend";
  import { play } from "./sfx";

  let {
    value,
    left,
    up,
    readOnly,
    onChange,
  }: {
    /// Its number, or "" for the battle's own view.
    value: string;
    /// Pixels a second to the left and up.
    left: string;
    up: string;
    readOnly: boolean;
    onChange: (key: "background" | "scroll" | "scroll.2", value: string) => void;
  } = $props();

  interface Picture {
    id: number;
    own: boolean;
  }
  let all = $state<Picture[]>([]);
  let dialog = $state<HTMLDialogElement | null>(null);
  let busy = $state(false);
  const load = () => invoke<Picture[]>("effect_pictures").then((l) => (all = l));
  load().catch(() => {});

  const url = (id: number | string) => {
    const n = Number(id);
    return asset(`screen/95:${n + 1}/95:${n + 2}/95:${n}?zero=opaque&palfirst=8`);
  };
  // One turn of the picture, as eidos moves it.
  function moving(l: string, u: string) {
    const [x, y] = [Number(l) || 0, Number(u) || 0];
    if (!x && !y) return "";
    const last = (v: number, size: number) => (v ? `${size / Math.abs(v)}s` : "0s");
    return `animation: effect-left ${last(x, 256)} linear infinite ${x < 0 ? "reverse" : ""}, effect-up ${last(y, 256)} linear infinite ${y < 0 ? "reverse" : ""};`;
  }
  function pick(id: string) {
    play("select");
    onChange("background", id);
    if (!id) {
      onChange("scroll", "");
      onChange("scroll.2", "");
    }
    dialog?.close();
  }
  async function addOwn() {
    const path = await openFile({ multiple: false, title: "Choose a picture", filters: [{ name: "PNG", extensions: ["png"] }] });
    if (typeof path !== "string") return;
    busy = true;
    try {
      const id = await invoke<number>("add_effect_picture", { path });
      await load();
      pick(String(id));
    } catch (e) {
      toast(String(e));
      play("cancel");
    } finally {
      busy = false;
    }
  }
</script>

<div class="picture">
  <button class="view" disabled={readOnly} onclick={() => (dialog?.showModal(), play("select"))} aria-label="Choose the picture">
    {#if value}<span class="pic" style={`background-image:url("${url(value)}");${moving(left, up)}`}></span>{:else}<span class="muted">The battle's own view</span>{/if}
  </button>
  <div class="side">
    <span class="name">Picture behind the battle</span>
    <div class="buttons">
      <button disabled={readOnly} onclick={() => (dialog?.showModal(), play("select"))}>Choose</button>
      {#if value}<button disabled={readOnly} onclick={() => pick("")}>Remove</button>{/if}
    </div>
    {#if value}
      <label>Moves left (pixels a second)
        <input type="range" min="-120" max="120" step="5" value={left || "0"} disabled={readOnly} oninput={(e) => onChange("scroll", e.currentTarget.value === "0" ? "" : e.currentTarget.value)} />
        <span class="small muted">{left || 0}</span>
      </label>
      <label>Moves up (pixels a second)
        <input type="range" min="-120" max="120" step="5" value={up || "0"} disabled={readOnly} oninput={(e) => onChange("scroll.2", e.currentTarget.value === "0" ? "" : e.currentTarget.value)} />
        <span class="small muted">{up || 0}</span>
      </label>
    {/if}
  </div>
</div>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} class="window" aria-label="Picture behind the battle" onclick={(e) => e.target === dialog && dialog?.close()}>
  <header>
    <h3>Picture behind the battle</h3>
    <span class="spacer"></span>
    <button disabled={busy} onclick={addOwn}>Add a PNG</button>
    <button onclick={() => dialog?.close()}>Close</button>
  </header>
  <div class="all">
    {#each all.filter((p) => p.own).reverse() as p (p.id)}
      <button class="pick" class:on={String(p.id) === value} onclick={() => pick(String(p.id))} aria-label={`Your picture ${p.id}`}><span class="pic" style={`background-image:url("${url(p.id)}")`}></span><span class="small">Yours</span></button>
    {/each}
    {#each all.filter((p) => !p.own) as p (p.id)}
      <button class="pick" class:on={String(p.id) === value} onclick={() => pick(String(p.id))} aria-label={`Picture ${p.id / 3 + 1}`}><span class="pic" style={`background-image:url("${url(p.id)}")`}></span></button>
    {/each}
  </div>
</dialog>

<style>
  .picture {
    display: flex;
    flex-wrap: wrap;
    gap: 0.9rem;
  }
  .view,
  .pick {
    display: grid;
    place-items: center;
    gap: 0.15rem;
    padding: 0.2rem;
    border: 2px solid var(--rim);
  }
  .view {
    min-width: 256px;
    min-height: 192px;
  }
  .on {
    border-color: var(--accent);
  }
  .pic {
    display: block;
    width: 256px;
    height: 192px;
    image-rendering: pixelated;
  }
  .pick .pic {
    width: 192px;
    height: 144px;
    background-size: 384px 384px;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-width: 14rem;
  }
  .buttons,
  header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  label {
    display: grid;
    gap: 0.1rem;
  }
  .spacer {
    flex: 1;
  }
  .small {
    font-size: 0.8rem;
  }
  h3 {
    margin: 0;
  }
  dialog {
    width: min(56rem, calc(100vw - 2rem));
    max-height: calc(100vh - 4rem);
    padding: 1rem 1.2rem;
    color: inherit;
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.55);
  }
  .all {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 0.5rem;
    margin-top: 0.8rem;
  }
  @keyframes -global-effect-left {
    to {
      background-position-x: -256px;
    }
  }
  @keyframes -global-effect-up {
    to {
      background-position-y: -256px;
    }
  }
</style>
