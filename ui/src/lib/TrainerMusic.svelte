<script lang="ts">
  // The battle music of a trainer (core trainer_music.rs): the song of its
  // class, or one of its own, saved with the entry's Save in a table of the mod.
  import { onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { asset } from "./backend";
  import { soundLabel } from "./fieldnames";
  import { useParts } from "./parts.svelte";

  let {
    trainer,
    trainerClass,
    version,
    readOnly,
  }: {
    trainer: number;
    /// The class as the editor holds it, saved or not.
    trainerClass: number | null;
    version: number;
    readOnly: boolean;
  } = $props();

  interface Song {
    id: number;
    name: string;
    label: string | null;
    trainers: string[];
    added: boolean;
  }
  interface Stored {
    song: number | null;
    /// The name of an added song.
    added: string | null;
    blocked: string | null;
    ownRule: string | null;
    otherRules: string[];
  }

  /// The class's song, as a choice of the list.
  const BY_CLASS = -1;
  /// A stored added song the sound archive no longer has.
  const GONE = -2;

  let songs = $state<Song[]>([]);
  let places = $state<Record<number, string>>({});
  let classSongs = $state<number[]>([]);
  let needs = $state<string | null>(null);
  let stored = $state<Stored | null>(null);
  let value = $state(BY_CLASS);
  let original = $state(BY_CLASS);
  /// The trainer `value` belongs to. Null while another one loads.
  let loaded = $state<number | null>(null);
  let error = $state<string | null>(null);
  // Unsaved choices of trainers left behind.
  const drafts = new Map<number, number>();

  onMount(() => {
    invoke<Song[]>("trainer_songs")
      .then((s) => (songs = s))
      .catch((e) => (error = String(e)));
    invoke<Record<number, string>>("music_places")
      .then((p) => (places = p))
      .catch(() => {});
    return stop;
  });

  $effect(() => {
    const at = trainer;
    void version;
    untrack(() => {
      if (loaded !== null && value !== original) drafts.set(loaded, value);
      if (loaded !== at) stop();
      loaded = null;
      invoke<[Stored, number[], string | null]>("trainer_music", { trainer: at })
        .then(([s, c, n]) => {
          if (trainer !== at) return;
          stored = s;
          classSongs = c;
          needs = n;
          original = s.song ?? (s.added ? GONE : BY_CLASS);
          value = drafts.get(at) ?? original;
          drafts.delete(at);
          loaded = at;
          error = null;
        })
        .catch((e) => trainer === at && (error = String(e)));
    });
  });

  const parts = useParts();
  $effect(() => {
    if (readOnly) return;
    return parts?.register("trainerMusic", {
      dirty: () => loaded !== null && value !== original,
      save: async () => {
        await invoke("set_trainer_music", { trainer: loaded, song: value === BY_CLASS ? null : value });
        original = value;
      },
      discard: () => (value = original),
    });
  });

  const classSong = $derived(trainerClass === null ? null : (classSongs[trainerClass] ?? null));
  const chosen = $derived(value === BY_CLASS ? classSong : value === GONE ? null : value);

  const nameOf = (id: number) => {
    const s = songs.find((s) => s.id === id);
    return s ? (s.label ?? soundLabel(s.name).name) : null;
  };
  // "Champion (Alder)", "Ghetsis", "My song (added by this mod)", "Gate (Route 6)".
  function text(s: Song): string {
    const name = s.label ?? soundLabel(s.name).name;
    const who = s.trainers.join(", ");
    const more = s.added ? "added by this mod" : who && !name.includes(who) ? who : (places[s.id] ?? "");
    return more ? `${name} (${more})` : name;
  }
  const options = $derived.by((): [number, string][] => {
    const byClass = classSong === null ? null : nameOf(classSong);
    const list: [number, string][] = [
      [BY_CLASS, byClass ? `From the trainer class: ${byClass}` : "From the trainer class"],
      ...songs.map((s): [number, string] => [s.id, text(s)]),
    ];
    if (songs.length && value !== BY_CLASS && !songs.some((s) => s.id === value)) list.push([value, `Missing song ${value === GONE ? (stored?.added ?? "") : value}`]);
    return list;
  });

  let playing = $state<number | null>(null);
  let loading = $state(false);
  let audio: HTMLAudioElement | null = null;
  function stop() {
    audio?.pause();
    audio = null;
    playing = null;
    loading = false;
  }
  function play(id: number) {
    stop();
    error = null;
    // Songs loop: a minute of it.
    const a = new Audio(asset(`sound/${id}?seconds=60`, version));
    audio = a;
    playing = id;
    loading = true;
    a.oncanplay = () => audio === a && (loading = false);
    a.onended = () => audio === a && stop();
    const fail = () => {
      if (audio !== a) return;
      stop();
      error = "This song could not be played.";
    };
    a.onerror = fail;
    a.play().catch(fail);
  }
  // Another choice stops the song that plays.
  $effect(() => {
    const id = chosen;
    untrack(() => playing !== null && playing !== id && stop());
  });
</script>

<div class="window block music">
  <span class="name">Battle music</span>
  <div class="row">
    <div class="pick">
      <SearchSelect bind:value {options} disabled={readOnly || loaded === null || !!stored?.blocked || (!!stored?.ownRule && original === BY_CLASS)} label="Battle music" />
    </div>
    <button class="play" disabled={chosen === null} onclick={() => chosen !== null && (playing !== null ? stop() : play(chosen))}>
      {loading ? "..." : playing !== null ? "Stop" : "Play"}
    </button>
  </div>
  {#if error}<p class="bad">{error}</p>{/if}
  {#if stored?.blocked}
    <p class="muted">Battle music cannot be saved here: {stored.blocked} was not written by kenon.</p>
  {:else if stored?.ownRule}
    <p class="muted">Set by {stored.ownRule}.</p>
  {:else}
    {#each stored?.otherRules ?? [] as r}<p class="muted">{r} can also set it.</p>{/each}
    {#if value !== BY_CLASS && needs}<p class="muted">Requires eidos {needs} or later.</p>{/if}
  {/if}
</div>

<style>
  .music {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    padding: 0.9rem 1rem;
  }
  .name {
    font-size: 0.85rem;
    color: var(--muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .pick {
    width: min(30rem, 100%);
    min-width: 0;
  }
  .play {
    min-width: 4.2rem;
  }
  p {
    margin: 0;
    font-size: 0.85rem;
  }
</style>
