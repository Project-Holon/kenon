<script lang="ts">
  // The mod's history (core history.rs): one line of its states, the newest
  // on top, and going back to one.
  import { invoke } from "@tauri-apps/api/core";
  import { changeOrder } from "../lib/categories";
  import { toast } from "morphe/menu.svelte";
  import { play } from "../lib/sfx";

  let { readOnly, onBack, flush }: { readOnly: boolean; onBack: () => void; flush: () => Promise<void> } = $props();

  interface State {
    id: string;
    time: number;
    label: string;
    files: number;
  }
  interface Changed {
    how: "added" | "changed" | "removed";
    category: string;
    title: string;
  }
  const SHOWN = 200;
  let list = $state.raw<State[] | null>(null);
  let picked = $state<string | null>(null);
  let changed = $state.raw<Changed[] | null>(null);
  let busy = $state(false);
  let error = $state("");

  async function load() {
    await flush();
    list = await invoke<State[]>("history_list");
  }
  load().catch((e) => (error = String(e)));

  async function open(id: string) {
    picked = picked === id ? null : id;
    changed = null;
    if (!picked) return;
    play("select");
    const got = await invoke<Changed[]>("history_changed", { id }).catch((e) => (toast(String(e)), []));
    if (picked === id) changed = got;
  }
  async function back(s: State) {
    busy = true;
    try {
      await invoke("history_back", { id: s.id });
      play("save");
      toast(`Back to ${s.label}, ${clock(s.time)}`);
      picked = null;
      onBack();
      await load();
    } catch (e) {
      toast(String(e));
    } finally {
      busy = false;
    }
  }
  const clock = (t: number) => new Date(t * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const day = (t: number) => new Date(t * 1000).toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" });
  const WORD = { added: "Added", changed: "Changed", removed: "Removed" };
  // A state's changes by category, in the order of the sidebar.
  const groups = $derived.by(() => {
    const by = new Map<string, Changed[]>();
    for (const c of changed ?? []) (by.get(c.category) ?? by.set(c.category, []).get(c.category)!).push(c);
    return [...by].sort((a, b) => changeOrder(a[0]) - changeOrder(b[0]));
  });
</script>

<div class="history">
  <h2>History</h2>
  {#if error}
    <p class="bad">{error}</p>
  {:else if list && !list.length}
    <p class="muted">Each save adds a point here.</p>
  {:else if list}
    <ol>
      {#each list as s, i (s.id)}
        {#if i === 0 || day(s.time) !== day(list[i - 1].time)}<li class="day">{day(s.time)}</li>{/if}
        <li class="point" class:on={picked === s.id} class:now={i === 0}>
          <button class="row" aria-expanded={picked === s.id} onclick={() => open(s.id)}>
            <span class="time">{clock(s.time)}</span>
            <b>{s.label}</b>
            <span class="muted">{i === 0 ? "Now" : `${s.files} ${s.files === 1 ? "file" : "files"}`}</span>
          </button>
          {#if picked === s.id}
            <div class="detail">
              {#if !changed}
                <p class="muted">Loading...</p>
              {:else}
                {#each groups as [name, items] (name)}
                  <h4>{name}</h4>
                  <ul>
                    {#each items.slice(0, SHOWN) as c}<li><span class="how {c.how}">{WORD[c.how]}</span> {c.title}</li>{/each}
                    {#if items.length > SHOWN}<li class="muted">{items.length - SHOWN} more</li>{/if}
                  </ul>
                {/each}
                {#if i > 0 && !readOnly}<button class="primary" disabled={busy} onclick={() => back(s)}>Go back to this point</button>{/if}
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ol>
  {/if}
</div>

<style>
  .history {
    height: 100%;
    overflow: auto;
    padding: 1.25rem;
    box-sizing: border-box;
  }
  h2 {
    margin: 0 0 0.9rem;
    font-size: 1.35rem;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0.4rem 1.1rem 1rem;
    max-width: 60rem;
    border: 2px solid var(--rim);
    border-radius: var(--radius);
    background: var(--panel);
  }
  .day {
    padding: 0.7rem 0 0.3rem;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--muted);
  }
  .point {
    position: relative;
    margin-left: 0.45rem;
    padding-left: 1.4rem;
    border-left: 2px solid var(--rim);
  }
  .point::before {
    content: "";
    position: absolute;
    left: -7px;
    top: 0.85rem;
    width: 12px;
    height: 12px;
    box-sizing: border-box;
    border-radius: 50%;
    background: var(--panel-3);
    border: 2px solid var(--muted);
  }
  .point.now::before,
  .point.on::before {
    background: var(--accent);
    border-color: var(--accent);
  }
  .row {
    display: flex;
    align-items: baseline;
    gap: 0.8rem;
    width: 100%;
    padding: 0.5rem 0.7rem;
    text-align: left;
    background: none;
    border: 1px solid transparent;
    box-shadow: none;
  }
  .row b {
    flex: 1;
  }
  .row:hover,
  .on .row {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .time {
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .detail {
    padding: 0.3rem 0.7rem 0.9rem;
  }
  h4 {
    margin: 0.5rem 0 0.2rem;
  }
  ul {
    list-style: none;
    margin: 0 0 0.7rem;
    padding: 0;
    font-size: 0.9rem;
    max-height: 18rem;
    overflow: auto;
  }
  .how {
    display: inline-block;
    width: 4.6rem;
    font-size: 0.82rem;
    color: var(--muted);
  }
  .how.added {
    color: var(--ok);
  }
  .how.removed,
  .bad {
    color: var(--bad);
  }
</style>
