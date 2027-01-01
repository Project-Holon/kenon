<script lang="ts">
  // The flags of the game and the mod (core scriptnames.rs): what each one
  // says, where scripts and people use it, and which are free.
  import { invoke } from "@tauri-apps/api/core";
  import { debounced, once } from "morphe/cache.svelte";
  import VirtualList from "../lib/VirtualList.svelte";

  let { version, onOpen }: { version: number; onOpen: (file: number) => void } = $props();

  interface Use {
    file: number | null;
    part: string;
    zone: number | null;
    writes: boolean;
  }
  interface Flag {
    number: number;
    name: string;
    help: string;
    uses: Use[];
  }
  let all = $state.raw<Flag[]>([]);
  let free = $state.raw<number[]>([]);
  let places = $state.raw(new Map<number, string>());
  let filter = $state("");
  let show = $state<"used" | "map" | "free">("used");
  let picked = $state<number | null>(null);
  let error = $state("");
  let loaded = $state(false);

  $effect(() => {
    void version;
    invoke<[Flag[], number[]]>("flags")
      .then(([f, n]) => ((all = f), (free = n), (loaded = true)))
      .catch((e) => (error = String(e)));
  });
  once("zone-names", () => invoke<{ id: number; name: string }[]>("zones"))
    .then((z) => (places = new Map(z.map((x) => [x.id, x.name]))))
    .catch(() => {});

  /// Flags the game clears each time a map is entered.
  const MAP = 99;
  const placesOf = (f: Flag) => [...new Set(f.uses.filter((u) => u.zone !== null).map((u) => places.get(u.zone!) ?? `Map ${u.zone}`))];
  const query = debounced(() => filter);
  const shown = $derived.by(() => {
    const q = query.value.trim().toLowerCase();
    const list: Flag[] = show === "free" ? free.map((number) => ({ number, name: "", help: "", uses: [] })) : all.filter((f) => f.number <= MAP === (show === "map"));
    return q ? list.filter((f) => String(f.number) === q || f.name.toLowerCase().includes(q) || placesOf(f).some((p) => p.toLowerCase().includes(q))) : list;
  });
  const flag = $derived(all.find((f) => f.number === picked) ?? (picked === null ? null : { number: picked, name: "", help: "", uses: [] }));
  const TABS = [
    ["used", "Saved"],
    ["map", "Cleared by maps"],
    ["free", "Free"],
  ] as const;
</script>

<div class="flags">
  <aside>
    <div class="list-head"><input class="search" placeholder="Search number, name or place" bind:value={filter} /></div>
    <div class="sec-tabs" role="tablist">
      {#each TABS as [id, label]}<button role="tab" aria-selected={show === id} onclick={() => (show = id)}>{label}</button>{/each}
    </div>
    <VirtualList items={shown} height={40} key={(f) => f.number} label="Flags">
      {#snippet row(f)}
        <button class="item" class:on={f.number === picked} onclick={() => (picked = f.number)}>
          <span class="num">{f.number}</span>
          <span class="who">{f.name || placesOf(f).join(", ") || (show === "free" ? "" : "No name")}</span>
        </button>
      {/snippet}
      {#snippet empty()}<p class="muted pad">{error || (loaded ? "No flag found." : "Loading...")}</p>{/snippet}
    </VirtualList>
  </aside>
  <section>
    {#if show === "map"}
      <p class="warn" role="status">The game clears flags 1 to 99 each time a map is entered. Use a free flag for anything that has to last.</p>
    {/if}
    {#if flag}
      <div class="title">
        <span class="big">{flag.number}</span>
        <div>
          <h2>{flag.name || (show === "free" ? "Free flag" : "No name")}</h2>
          {#if flag.help}<p class="muted">{flag.help}</p>{/if}
        </div>
      </div>
      {#if flag.uses.length}
        <table>
          <thead><tr><th>Place</th><th>Used by</th><th></th><th></th></tr></thead>
          <tbody>
            {#each flag.uses as u}
              <tr>
                <td>{u.zone === null ? "Shared scripts" : (places.get(u.zone) ?? `Map ${u.zone}`)}</td>
                <td>{u.part}</td>
                <td><span class="does" class:writes={u.writes}>{u.file === null ? "Hidden by it" : u.writes ? "Changes it" : "Reads it"}</span></td>
                <td class="end">{#if u.file !== null}<button class="open" onclick={() => onOpen(u.file!)}>Open script</button>{/if}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <p class="muted">No script or person uses it.</p>
      {/if}
    {:else}
      <p class="muted">Select a flag.</p>
    {/if}
  </section>
</div>

<style>
  .flags {
    display: grid;
    grid-template-columns: 21rem minmax(0, 1fr);
    height: 100%;
  }
  aside {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border-right: 2px solid var(--outline);
    background: var(--panel);
  }
  .list-head {
    padding: 0.7rem 0.8rem 0.3rem;
  }
  section {
    overflow: auto;
    padding: 1.25rem;
  }
  h2,
  .title p {
    margin: 0;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 1rem;
    margin-bottom: 1.1rem;
  }
  .big {
    min-width: 4.2rem;
    box-sizing: border-box;
    padding: 0.5rem 0.7rem;
    border: 2px solid var(--outline);
    border-radius: var(--radius);
    background: var(--panel);
    font-size: 1.35rem;
    font-weight: 800;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0 0.8rem;
    text-align: left;
    background: none;
    border: none;
    box-shadow: none;
  }
  .item.on {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .num {
    min-width: 2.8rem;
    font-weight: 700;
  }
  .who {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
  }
  table {
    width: 100%;
    max-width: 60rem;
    border-spacing: 0;
    overflow: hidden;
    border: 2px solid var(--rim);
    border-radius: var(--radius);
    background: var(--panel);
  }
  th,
  td {
    padding: 0.55rem 1rem;
    text-align: left;
  }
  th {
    color: var(--muted);
    font-size: 0.8rem;
    background: var(--panel-2);
  }
  td {
    border-top: 1px solid var(--rim);
  }
  .end {
    text-align: right;
  }
  .does {
    padding: 0.1rem 0.6rem;
    border-radius: 999px;
    background: var(--panel-3);
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
    white-space: nowrap;
  }
  .does.writes {
    background: color-mix(in srgb, var(--accent) 16%, var(--panel));
    color: var(--ink);
  }
  .open {
    padding: 0.15rem 0.6rem;
  }
  .warn {
    margin: 0 0 0.9rem;
    color: var(--gold);
  }
  .pad {
    padding: 0.8rem;
  }
</style>
