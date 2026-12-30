<script lang="ts">
  // Brings a .glb or .obj mesh into a model set, over one of its models or
  // beside them (core meshimport.rs).
  import { tick, untrack } from "svelte";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { meshExport, meshImport, meshPreview, meshRemove, meshTargets, type MeshPreview, type MeshTarget } from "./backend";
  import { play } from "./sfx";

  /// `at` is where the shown model's file starts in the member. The panel then
  /// begins with that model.
  let { arc, member, at, onDone }: { arc: number; member: number; at?: number; onDone: () => void | Promise<void> } = $props();

  const ADD = -1;
  let models = $state<MeshTarget[]>([]);
  let canAdd = $state(false);
  let places = $state<string[]>([]);
  let blocked = $state<string | null>(null);
  let choice = $state(0);
  let path = $state<string | null>(null);
  let scale = $state(1);
  let maxTexture = $state(128);
  let colors = $state(16);
  let bothSides = $state(false);
  let keep = $state(true);
  let exported = $state<{ name: string; notes: string[] } | null>(null);
  /// The file was just chosen, and nothing said yet where it goes.
  let fresh = false;
  let info = $state<MeshPreview | null>(null);
  let error = $state<string | null>(null);
  let result = $state<string | null>(null);
  let resultNotes = $state<string[]>([]);
  let busy = $state(false);

  const target = $derived(models.find((m) => m.index === choice) ?? null);
  const fileName = $derived(path?.split(/[\\/]/).pop() ?? "");
  const ready = $derived(
    !busy && !!path && !!info && !info.problems.length && scale > 0 && (choice === ADD ? canAdd : !!target && !target.blocked),
  );

  const size = (s: [number, number, number]) => s.map((v) => v.toFixed(1)).join(" x ");
  const names = (list: string[]) =>
    list.slice(0, 4).join(", ") + (list.length > 4 ? ` and ${list.length - 4} more` : "");
  const label = (m: MeshTarget) => (m.id === null ? m.name : `${m.id} ${m.name}`);

  async function load(a: number, m: number, keep: boolean) {
    try {
      const t = await meshTargets(a, m);
      if (a !== arc || m !== member) return;
      models = t.models;
      canAdd = t.canAdd;
      places = t.places;
      blocked = null;
      if (!keep) {
        const shown = t.models.find((x) => x.at === at);
        choice = (shown ?? t.models.find((x) => !x.blocked) ?? t.models[0])?.index ?? ADD;
      }
    } catch (e) {
      if (a !== arc || m !== member) return;
      models = [];
      canAdd = false;
      places = [];
      blocked = String(e);
    }
  }

  $effect(() => {
    void [arc, member, at];
    // The member changes places while an import of this panel ends: what it
    // says stays.
    if (untrack(() => busy)) return;
    result = null;
    resultNotes = [];
    error = null;
    exported = null;
    void load(arc, member, false);
  });

  // The preview follows the file and the options. The last request wins.
  let request = 0;
  $effect(() => {
    const p = path;
    const options = { scale, maxTexture, colors, bothSides, keep };
    const [a, m, replace] = [arc, member, choice === ADD ? null : choice];
    const n = ++request;
    if (!p || !(scale > 0)) {
      info = null;
      return;
    }
    meshPreview(a, m, replace, p, options)
      .then((r) => {
        if (n !== request) return;
        info = r;
        error = null;
        // One made from a game model most likely becomes a new one.
        if (fresh && r.like && canAdd) choice = ADD;
        fresh = false;
      })
      .catch((e) => {
        if (n !== request) return;
        info = null;
        error = String(e);
      });
  });

  async function pick() {
    const picked = await open({ title: "Choose a mesh", filters: [{ name: "Mesh", extensions: ["glb", "obj"] }] });
    if (typeof picked !== "string") return;
    path = picked;
    fresh = true;
    result = null;
    resultNotes = [];
  }

  /// The model on show, which a .glb can be made of.
  const shown = $derived(target ? { at: target.at, name: target.name } : at !== undefined ? { at, name: "model" } : null);

  async function saveGlb() {
    if (!shown) return;
    const name = shown.name;
    const to = await save({ title: "Export .glb", defaultPath: `${name}.glb`, filters: [{ name: "Mesh", extensions: ["glb"] }] });
    if (!to) return;
    busy = true;
    error = null;
    exported = null;
    try {
      exported = { name, notes: await meshExport(arc, member, shown.at, to) };
      play("save");
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  /// The scale that makes the mesh as tall as the model it replaces.
  function fit() {
    if (!info || !target || !(info.size[1] > 0) || !(target.size[1] > 0)) return;
    scale = Number(((scale * target.size[1]) / info.size[1]).toPrecision(4));
  }

  async function run() {
    if (!path || !ready) return;
    busy = true;
    error = null;
    result = null;
    try {
      const added = choice === ADD;
      const r = await meshImport(arc, member, added ? null : choice, path, { scale, maxTexture, colors, bothSides, keep });
      resultNotes = r.notes.filter((n) => !info?.notes.includes(n));
      result = added ? `Added as model ${r.id}. Place it on the map in World.` : "Imported.";
      play("save");
      await load(arc, member, true);
      if (added) choice = r.index;
      await onDone();
      await tick();
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!target?.added) return;
    const id = target.id;
    busy = true;
    error = null;
    result = null;
    resultNotes = [];
    try {
      await meshRemove(arc, member, target.index);
      result = `Model ${id} is removed.`;
      play("cancel");
      await load(arc, member, false);
      await onDone();
      await tick();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<section class="mesh-import" aria-label="Import a mesh">
  <h3>Export</h3>
  <div class="row">
    <button onclick={saveGlb} disabled={busy || !shown}>Export .glb</button>
    <span class="muted">{target ? label(target) : ""}</span>
  </div>
  {#if exported}
    <p>{exported.name} is saved. Edit it in a 3D program, then import the file below.</p>
    {#each exported.notes as n, i (i)}<p class="muted">{n}</p>{/each}
  {/if}
  <h3>Import a mesh</h3>
  {#if blocked}
    <p class="muted">{blocked}</p>
  {:else}
    <div class="row">
      <button onclick={pick} disabled={busy}>Choose file</button>
      <span class:muted={!path} title={path ?? ""}>{path ? fileName : ".glb, or .obj with PNG textures"}</span>
    </div>

    <label>
      <span>Replaces</span>
      <select bind:value={choice} disabled={busy}>
        {#each models as m (m.index)}
          <option value={m.index}>{label(m)}</option>
        {/each}
        {#if canAdd}<option value={ADD}>Nothing, add a new model</option>{/if}
      </select>
    </label>
    {#if target?.blocked}<p class="bad">This model cannot be replaced. {target.blocked}</p>{/if}
    {#if target?.id != null}
      <p class="muted" title={target.placed.join(", ")}>
        {target.placed.length ? `Placed in ${names(target.placed)}. Changes show there.` : "Not placed on any map."}
      </p>
    {/if}
    {#if target?.missing.length}
      <p class="bad" title={target.missing.join(", ")}>
        This spot borders {names(target.missing)}, with another model set. Seen from there, the game draws a default model.
      </p>
    {/if}
    {#if target?.added}
      <div class="row"><button onclick={remove} disabled={busy}>Remove this model</button></div>
    {/if}
    {#if places.length}
      <p class="muted" title={places.join(", ")}>This set is used by {names(places)}. {choice === ADD ? "The new model can be placed there." : ""}</p>
    {/if}
    {#if target?.beside}<p class="muted">The game attaches {target.beside} to this model. Its position does not change.</p>{/if}
    {#if target?.moves}<p class="muted">This model is animated. The import is not.</p>{/if}

    <label>
      <span>Scale</span>
      <input type="number" min="0.001" step="any" bind:value={scale} disabled={busy} />
      <button onclick={fit} disabled={busy || !info || !target}>Match height</button>
    </label>
    <p class="muted">Tiles for one unit of the file.</p>

    <label>
      <span>Largest texture</span>
      <select bind:value={maxTexture} disabled={busy}>
        {#each [32, 64, 128, 256, 512, 1024] as n (n)}<option value={n}>{n}</option>{/each}
      </select>
    </label>
    <label>
      <span>Colors per texture</span>
      <select bind:value={colors} disabled={busy}>
        <option value={16}>16</option>
        <option value={256}>256</option>
      </select>
    </label>

    <label class="check">
      <input type="checkbox" bind:checked={bothSides} disabled={busy} />
      Show faces from behind
    </label>
    {#if info?.like}
      <label class="check">
        <input type="checkbox" bind:checked={keep} disabled={busy} />
        Keep the material settings of {info.like}
      </label>
    {/if}

    {#if info}
      <table>
        <thead>
          <tr><th></th><th>New</th>{#if target}<th>Now</th>{/if}</tr>
        </thead>
        <tbody>
          <tr>
            <th>Size in tiles</th>
            <td>{size(info.size)}</td>
            {#if target}<td>{size(target.size)}</td>{/if}
          </tr>
          <tr>
            <th>Triangles</th>
            <td>{info.triangles}</td>
            {#if target}<td>{target.triangles}</td>{/if}
          </tr>
          <tr>
            <th>Textures</th>
            <td>{info.textures.length} ({(info.textureBytes / 1024).toFixed(1)} KB)</td>
            {#if target}<td></td>{/if}
          </tr>
        </tbody>
      </table>
      <p class="muted">Size is width, height, depth. The DS draws 2048 triangles a frame for the whole map.</p>
      {#each info.textures as t, i (i)}
        {#if t.width !== t.fromWidth || t.height !== t.fromHeight}
          <p class="muted">{t.name}: {t.fromWidth}x{t.fromHeight} becomes {t.width}x{t.height}.</p>
        {/if}
        {#if t.fromColors > t.colors}
          <p class="muted">{t.name}: {t.fromColors} colors become {t.colors}.</p>
        {/if}
      {/each}
      {#each info.notes as n, i (i)}<p class="muted">{n}</p>{/each}
      {#each info.problems as p, i (i)}<p class="bad">{p}</p>{/each}
    {/if}

    {#if error}<p class="bad">{error}</p>{/if}
    {#if result}<p>{result}</p>{/if}
    {#each resultNotes as n, i (i)}<p class="bad">{n}</p>{/each}
    <div class="row">
      <button class="primary" disabled={!ready} onclick={run}>Import</button>
    </div>
  {/if}
</section>

<style>
  .mesh-import {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  h3,
  p {
    margin: 0;
  }
  .row,
  label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .row span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  label > span {
    flex: 0 0 9rem;
  }
  label select {
    min-width: 0;
  }
  input[type="number"] {
    width: 6rem;
  }
  table {
    border-collapse: collapse;
  }
  th,
  td {
    text-align: left;
    font-weight: normal;
    padding: 0.15rem 0.75rem 0.15rem 0;
  }
  .bad {
    color: var(--bad);
  }
</style>
