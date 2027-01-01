<script lang="ts">
  // The picked command's settings.
  import { invoke } from "@tauri-apps/api/core";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { once } from "morphe/cache.svelte";
  import { asset, type SoundInfo } from "../backend";
  import { enumValues } from "../tables";
  import { colorHex, colorStored, fieldsOf, shown, stored, titleOf, type Field } from "./fields";
  import type { Cmd } from "./model";

  let {
    cmd,
    at,
    many,
    readOnly,
    onArg,
    onRemove,
    onDuplicate,
    onHear,
  }: {
    cmd: Cmd;
    /// The frame it starts at.
    at: number;
    many: number;
    readOnly: boolean;
    /// A new value; `live` while a slider is still moving.
    onArg: (i: number, v: string, live: boolean) => void;
    onRemove: () => void;
    onDuplicate: (() => void) | null;
    onHear: (sound: number) => void;
  } = $props();

  interface File {
    index: number;
    emitters: number;
    moves: number[];
    effects: number[];
  }
  let moves = $state.raw<string[]>([]);
  let files = $state.raw<File[]>([]);
  let sounds = $state.raw<SoundInfo[]>([]);
  enumValues("move").then((m) => (moves = m));
  once("particle-list", () => invoke<File[]>("particle_list")).then((f) => (files = f));
  once("sound-list", () => invoke<SoundInfo[]>("sounds")).then((s) => (sounds = s.filter((x) => x.group === "effect")));

  const fields = $derived(fieldsOf(cmd));
  const key = $derived(Number(cmd.args[fields.find((f) => f.kind === "particles")?.i ?? -1]));
  const file = $derived(files.find((f) => f.index === key));
  const fileNames = $derived(
    files.map((f): [number, string] => [f.index, `${f.index} ${f.moves.length ? f.moves.map((m) => moves[m] ?? m).join(", ") : f.effects.length ? "Battle effect" : "Unused"}`]),
  );
  const pretty = (n: string) => n.replace(/^SEQ_SE_?/, "").replaceAll("_", " ").toLowerCase();
  const soundNames = $derived(sounds.map((s): [number, string] => [s.index, `${s.index} ${pretty(s.name)}`]));
  const value = (f: Field & { kind: "number" }) => shown(f, cmd.args[f.i]);
  const typed = (f: Field & { kind: "number" }, v: string, live: boolean) => {
    if (v !== "" && Number.isFinite(Number(v))) onArg(f.i, stored(f, Number(v)), live);
  };
</script>

<div class="inspector">
  <header>
    <h3>{titleOf(cmd.name)}</h3>
    <span class="muted">Frame {at}</span>
  </header>
  {#if many > 1}<p class="muted many">{many} selected. Settings are for the last one.</p>{/if}
  <div class="fields">
    {#each fields as f (f.i)}
      <div class="field" title={f.hint || undefined}>
        <span class="label">{f.label}</span>
        <span class="ctl">
          {#if f.kind === "choice"}
            <select value={cmd.args[f.i]} disabled={readOnly} aria-label={f.label} onchange={(e) => onArg(f.i, e.currentTarget.value, false)}>
              {#each f.options as [v, t]}<option value={v}>{t}</option>{/each}
            </select>
          {:else if f.kind === "flag"}
            <input type="checkbox" checked={cmd.args[f.i] !== "0"} disabled={readOnly} aria-label={f.label} onchange={(e) => onArg(f.i, e.currentTarget.checked ? "1" : "0", false)} />
          {:else if f.kind === "color"}
            <input type="color" value={colorHex(cmd.args[f.i])} disabled={readOnly} aria-label={f.label} oninput={(e) => onArg(f.i, colorStored(e.currentTarget.value), true)} onchange={(e) => onArg(f.i, colorStored(e.currentTarget.value), false)} />
          {:else if f.kind === "particles"}
            <SearchSelect value={Number(cmd.args[f.i])} options={fileNames} disabled={readOnly} label={f.label} onchange={(v) => onArg(f.i, String(v), false)} />
          {:else if f.kind === "emitter"}
            <select value={cmd.args[f.i]} disabled={readOnly} aria-label={f.label} onchange={(e) => onArg(f.i, e.currentTarget.value, false)}>
              {#each { length: Math.max(file?.emitters ?? 0, Number(cmd.args[f.i]) + 1) }, k}<option value={String(k)}>{k + 1}</option>{/each}
            </select>
          {:else if f.kind === "sound"}
            <SearchSelect value={Number(cmd.args[f.i])} options={soundNames} disabled={readOnly} label={f.label} onchange={(v) => onArg(f.i, String(v), false)} />
            <button class="hear" onclick={() => onHear(Number(cmd.args[f.i]))}>Play</button>
          {:else if f.kind === "text"}
            <input value={cmd.args[f.i]} disabled={readOnly} aria-label={f.label} onchange={(e) => onArg(f.i, e.currentTarget.value, false)} />
          {:else}
            {#if f.slider}
              <input type="range" min={f.slider[0]} max={f.slider[1]} step={f.step} value={value(f)} disabled={readOnly} aria-label={f.label} oninput={(e) => typed(f, e.currentTarget.value, true)} onchange={(e) => typed(f, e.currentTarget.value, false)} />
            {/if}
            <input class="num" class:wide={!f.slider} type="number" step={f.step} value={value(f)} disabled={readOnly} aria-label={f.label} onchange={(e) => typed(f, e.currentTarget.value, false)} />
            {#if f.suffix}<span class="unit">{f.suffix}</span>{/if}
          {/if}
        </span>
      </div>
      {#if f.kind === "particles" && file}
        <div class="tex">
          {#each { length: Math.min(6, file.emitters) }, k}
            <img class="px" src={asset(`spatex/${file.index}/${k}`)} alt="" onerror={(e) => ((e.currentTarget as HTMLElement).style.display = "none")} />
          {/each}
        </div>
      {/if}
    {/each}
    {#if !fields.length}<p class="muted">No settings.</p>{/if}
  </div>
  {#if !readOnly}
    <footer>
      {#if onDuplicate}<button onclick={onDuplicate}>Duplicate</button>{/if}
      <button onclick={onRemove}>Remove</button>
    </footer>
  {/if}
</div>

<style>
  .inspector {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }
  header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.6rem;
    padding: 0.6rem 0.9rem 0.4rem;
  }
  h3 {
    margin: 0;
  }
  .many {
    margin: 0;
    padding: 0 0.9rem 0.3rem;
    font-size: 0.82rem;
  }
  .fields {
    flex: 1;
    overflow: auto;
    padding: 0.2rem 0.9rem;
  }
  .field {
    display: grid;
    grid-template-columns: 7.2rem minmax(0, 1fr);
    align-items: center;
    gap: 0.5rem;
    min-height: 2.05rem;
  }
  .label {
    font-size: 0.85rem;
    color: var(--muted);
    line-height: 1.15;
  }
  .ctl {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .ctl select,
  .ctl > :global(div) {
    flex: 1;
    min-width: 0;
  }
  .ctl input[type="range"] {
    flex: 1;
    min-width: 3rem;
  }
  .ctl input,
  .ctl select {
    padding: 0.15rem 0.4rem;
    font-size: 0.88rem;
  }
  .ctl input[type="range"] {
    padding: 0;
  }
  .num {
    width: 4.4rem;
  }
  .unit {
    font-size: 0.8rem;
    color: var(--muted);
  }
  .hear {
    padding: 0.15rem 0.6rem;
  }
  .tex {
    display: flex;
    gap: 0.3rem;
    padding: 0.1rem 0 0.4rem 7.7rem;
  }
  .tex img {
    width: 32px;
    height: 32px;
    object-fit: contain;
    image-rendering: pixelated;
    border: 1px solid var(--rim);
    border-radius: 4px;
    background: var(--stage);
  }
  footer {
    display: flex;
    gap: 0.5rem;
    padding: 0.5rem 0.9rem 0.7rem;
    border-top: 1px solid var(--rim);
  }
</style>
