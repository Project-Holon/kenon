<script lang="ts">
  import { onMount } from "svelte";
  import { open as openFile, save } from "@tauri-apps/plugin-dialog";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { lastRun, startEidos } from "../lib/eidosRun";
  import { edited, appStatus, closeProject, exportBw, isReady, setPair, setRom, type Status } from "../lib/backend";
  import { PAIRS, type Pair } from "../lib/games";
  import { ALL, groupsOf, HISTORY, pagesOf, rowsFor, INTERFACE_SCREENS, type Category, type Row } from "../lib/categories";
  import { play, setSfx, sfxOn } from "../lib/sfx";
  import { forget } from "morphe/cache.svelte";
  import { menu, openMenu } from "morphe/menu.svelte";
  import { forgetThumbs } from "../lib/thumbs";
  import ThemePicker from "../lib/ThemePicker.svelte";
  import ChangesDialog from "../lib/ChangesDialog.svelte";
  import GuidesDialog from "../lib/GuidesDialog.svelte";
  import { guideFor } from "../lib/guides";
  import { clearEnums } from "../lib/tables";
  import GraphicsBrowser from "../views/GraphicsBrowser.svelte";
  import InterfaceView from "../views/InterfaceView.svelte";
  import ParticlesView from "../views/ParticlesView.svelte";
  import SoundBrowser from "../views/SoundBrowser.svelte";
  import TextBrowser from "../views/TextBrowser.svelte";
  import FilesBrowser from "../views/FilesBrowser.svelte";
  import CryBrowser from "../views/CryBrowser.svelte";
  import TextureBrowser from "../views/TextureBrowser.svelte";
  import CharactersView from "../views/CharactersView.svelte";
  import FollowersView from "../views/FollowersView.svelte";
  import WorldMap from "../views/WorldMap.svelte";
  import ScriptsView from "../views/ScriptsView.svelte";
  import TableEditor from "../views/TableEditor.svelte";
  import AbilitiesView from "../views/AbilitiesView.svelte";
  import TypesView from "../views/TypesView.svelte";
  import MachinesView from "../views/MachinesView.svelte";
  import ShopsView from "../views/ShopsView.svelte";
  import { starting } from "../lib/templates";
  import AnimationsView from "../views/AnimationsView.svelte";
  import FlagsView from "../views/FlagsView.svelte";
  import TestOptions, { count as countOptions, keep as keepOptions, kept as keptOptions } from "../lib/TestOptions.svelte";
  import HistoryView from "../views/HistoryView.svelte";
  import TemplatesView from "../views/TemplatesView.svelte";
  import FindsView from "../views/FindsView.svelte";
  import StartersView from "../views/StartersView.svelte";
  import TerrainsView from "../views/TerrainsView.svelte";
  import GimmicksView from "../views/GimmicksView.svelte";
  import RomExport from "../lib/RomExport.svelte";
  import ModelsView from "../views/ModelsView.svelte";
  import ModSettings from "../views/ModSettings.svelte";
  import ModHooks from "../views/ModHooks.svelte";
  import ModRules from "../views/ModRules.svelte";
  import ModTables from "../views/ModTables.svelte";
  import ModTranslations from "../views/ModTranslations.svelte";
  import { LANGUAGES, textLang, loadLanguages, translating } from "../lib/textLang.svelte";
  import ModCode from "../views/ModCode.svelte";
  import ModConflicts from "../views/ModConflicts.svelte";

  let {
    status,
    readOnly,
    onStatus,
    onHome,
  }: { status: Status; readOnly: boolean; onStatus: (s: Status) => void; onHome: () => void } = $props();

  // A new project made from a template opens on the picking.
  let current = $state<Category>(ALL.find((c) => c.id === (starting() ? "templates" : "pokemon-icons"))!);
  let sound = $state(sfxOn());
  // Bumped after a save, so views reload what changed.
  let version = $state(0);
  let showChanges = $state(false);
  // Bumped when changes are undone from the list: the open view starts over.
  let reverts = $state(0);
  let reverted = false;

  // The entry a view opens on when another view sends the user there.
  let start = $state<number | undefined>(undefined);

  // The ROM's language and the reference ROMs, once a game is open.
  $effect(() => {
    if (isReady(status)) loadLanguages().catch(() => {});
  });

  function pick(c: Category) {
    if (c.id === current.id) return;
    play("select");
    start = undefined;
    current = c;
  }
  // The open screen's row stays in view in the sidebar (a link or a saved
  // choice can open one far down the list).
  $effect(() => {
    void current.id;
    queueMicrotask(() =>
      document.querySelector('nav.sidebar [aria-current="true"]')?.scrollIntoView({ block: "nearest" }),
    );
  });

  // Other views ask to open a category ("Open in Files" and the like).
  $effect(() => {
    const go = (e: Event) => {
      const d = (e as CustomEvent<{ category: string; index?: number }>).detail;
      openAt(d.category, d.index);
    };
    window.addEventListener("kenon:open", go);
    return () => window.removeEventListener("kenon:open", go);
  });

  // The Interface screen to show first (an INTERFACE_SCREENS id), when a
  // link names one.
  let interfaceScreen = $state<string | undefined>(undefined);

  // A page the other pair of games does not have yet: back to the first one.
  $effect(() => {
    const pages = pagesOf(status.pair);
    if (current.kind !== "history" && !pages.some((c) => c.id === current.id)) current = pages[0];
  });

  function openAt(id: string, index?: number) {
    if (INTERFACE_SCREENS.some((s) => s.id === id)) {
      interfaceScreen = id;
      id = "interface";
    }
    const c = pagesOf(status.pair).find((x) => x.id === id);
    if (!c) return;
    play("select");
    start = index;
    current = c;
  }

  // ---- the sidebar: a row is a subject, its pages are tabs over the view

  const groups = $derived(groupsOf(status.pair));
  const row = $derived(groups.flatMap((g) => g.rows).find((r) => r.tabs.some(([, c]) => c.id === current.id)));
  // A subject opens on the tab it was left on.
  const last = new Map<string, string>();
  $effect(() => {
    if (row) last.set(row.label, current.id);
  });
  function openRow(r: Row) {
    if (r === row) return;
    pick((r.tabs.find(([, c]) => c.id === last.get(r.label)) ?? r.tabs[0])[1]);
  }
  let query = $state("");
  let finder = $state<HTMLInputElement | null>(null);
  const found = $derived(query.trim() ? rowsFor(groups, query) : null);
  function findKey(e: KeyboardEvent) {
    if (e.key === "Enter" && found?.length) {
      openRow(found[0]);
      query = "";
    } else if (e.key === "Escape") query = "";
  }
  function shortcut(e: KeyboardEvent) {
    if (e.key === "Escape") prefs = false;
    if (e.key.toLowerCase() === "k" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      finder?.focus();
      finder?.select();
    }
  }

  async function saved() {
    edited();
    // Listings carry changed flags and names: ask again after an edit.
    forget("members/", "named/", "entries/");
    forgetThumbs();
    clearEnums();
    version++;
    point(current.label);
    onStatus(await appStatus());
  }

  // Each save is a point of the mod's history, a moment later so that
  // several files of one save make one point.
  let pending: string | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  function point(label: string) {
    if (readOnly || current.kind === "history") return;
    if (pending !== null && pending !== label) record();
    pending = label;
    clearTimeout(timer);
    timer = setTimeout(record, 2000);
  }
  async function record() {
    clearTimeout(timer);
    const label = pending;
    pending = null;
    if (label !== null) await invoke("history_record", { label }).catch((e) => console.error(e));
  }
  // The mod as it was before the first save.
  onMount(() => {
    if (!readOnly) invoke("history_record", { label: "Opened" }).catch((e) => console.error(e));
    return () => void record();
  });

  // The mod's part for the other pair of games, with that pair's ROM.
  async function changePair(pair: Pair) {
    if (pair === status.pair) return;
    play("select");
    onStatus(await setPair(pair));
    version += 1;
  }
  async function chooseRom() {
    const path = await openFile({ multiple: false, title: `Choose your ${pairName} ROM`, filters: [{ name: "Nintendo DS ROM", extensions: ["nds"] }] });
    if (typeof path === "string") onStatus(await setRom(path));
  }
  const pairName = $derived(PAIRS.find((p) => p.pair === status.pair)?.name ?? "");

  async function close() {
    play("cancel");
    onStatus(await closeProject());
    onHome();
  }

  let exportNote = $state("");
  let romExport = $state(false);
  let exportTimer: ReturnType<typeof setTimeout> | undefined;

  async function exportPackage() {
    play("decide");
    const name = status.project?.name ?? "mod";
    const path = await save({
      defaultPath: `${name}.bw`,
      filters: [{ name: "Mod package", extensions: ["bw"] }],
    });
    if (!path) return;
    try {
      await exportBw(path);
      exportNote = "Exported";
    } catch (e) {
      exportNote = `Export failed: ${e}`;
    }
    clearTimeout(exportTimer);
    exportTimer = setTimeout(() => (exportNote = ""), 5000);
  }

  // Test in game: eidos on the mod's own test save (core preview.rs).
  let testNote = $state("");
  let testOptions = $state(keptOptions());
  let showTest = $state(false);
  $effect(() => keepOptions(testOptions));
  let testTimer: ReturnType<typeof setTimeout> | undefined;
  function note(text: string) {
    testNote = text;
    clearTimeout(testTimer);
    testTimer = setTimeout(() => (testNote = ""), 8000);
  }
  async function testInGame() {
    play("decide");
    try {
      lastRun.kind = "test";
      if (!(await startEidos("test_in_game", { options: testOptions }))) return;
      note("Starting eidos");
    } catch (e) {
      note(String(e));
    }
  }
  $effect(() => {
    const off = listen<string>("preview-ended", (e) => e.payload && lastRun.kind === "test" && note(`eidos stopped: ${e.payload}`));
    return () => {
      off.then((f) => f());
      clearTimeout(testTimer);
    };
  });

  // ---- the top bar

  let prefs = $state(false);
  let guides = $state(false);
  function exportMenu(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    openMenu(e, [
      { label: "Mod package (.bw)", run: exportPackage },
      ...(status.pair === "bw" ? [{ label: "ROM (.nds)", run: () => ((romExport = true), play("decide")) }] : []),
    ]);
    // Under the button, not at the pointer.
    menu.x = box.left;
    menu.y = box.bottom + 4;
  }

  const changes = $derived(status.project?.changes.length ?? 0);
  const changeText = $derived(changes === 0 ? "No changes" : `${changes} change${changes === 1 ? "" : "s"}`);
</script>

<svelte:window onkeydown={shortcut} />

<div class="workspace">
  <header class="bar">
    <button class="home" onclick={() => (play("cancel"), onHome())} title="Back to the start screen">kenon</button>
    <div class="where">
      {#if readOnly}
        <strong>Game data</strong>
        <span class="tag" title="You are looking at the game. Open a project to change it.">read only</span>
      {:else if status.project}
        <strong title={status.project.name}>{status.project.name}</strong>
        <div class="seg" role="group" aria-label="The mod's changes">
          <button class:changed={changes > 0} onclick={() => ((showChanges = true), play("decide"))} title="See and undo what this project changes">{changeText}</button>
          <button class:on={current.kind === "history"} aria-pressed={current.kind === "history"} onclick={() => pick(HISTORY)} title="Every save, and the way back to it">History</button>
        </div>
        {#if status.pairs.length > 1}
          <div class="seg" role="group" aria-label="The mod's part for">
            {#each PAIRS as p (p.pair)}
              <button class:on={status.pair === p.pair} aria-pressed={status.pair === p.pair} title={p.name} onclick={() => changePair(p.pair)}>{p.pair === "bw" ? "B/W" : "B2/W2"}</button>
            {/each}
          </div>
        {/if}
      {/if}
    </div>
    <div class="right">
      {#if !readOnly && status.project}
        {#if exportNote}<span class="tag" role="status">{exportNote}</span>{/if}
        {#if testNote}<span class="tag" role="status">{testNote}</span>{/if}
        {#if translating()}<button class="tag" onclick={() => (prefs = !prefs)} title="Language for mod text">{LANGUAGES.find(([c]) => c === textLang.current)?.[1]} translation</button>{/if}
        {#if status.pair === "bw"}
          <div class="seg" role="group" aria-label="Test">
            <button class="primary" onclick={testInGame} title="Launches eidos with the saved mod on a separate test save without modifying your saves.">Test in game</button>
            <button onclick={() => (showTest = true)} title="Test options">Options{countOptions(testOptions) ? ` (${countOptions(testOptions)})` : ""}</button>
          </div>
        {/if}
        <button onclick={exportMenu} aria-haspopup="menu">Export <span class="down"></span></button>
      {/if}
      <button onclick={() => ((guides = true), play("decide"))} title="How things are done, step by step">Guides</button>
      <div class="prefs">
        <button class="gear" aria-label="Preferences" title="Preferences" aria-expanded={prefs} onclick={() => ((prefs = !prefs), play("select"))}>
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M2 4h6M12 4h2M2 8h2M8 8h6M2 12h7M13 12h1" /><circle cx="10" cy="4" r="1.7" /><circle cx="6" cy="8" r="1.7" /><circle cx="11" cy="12" r="1.7" /></svg>
        </button>
        {#if prefs}
          <div class="away" role="presentation" onclick={() => (prefs = false)}></div>
          <div class="window drop" role="dialog" aria-label="Preferences">
            {#if !readOnly && status.project}
              <label class="pref">
                <span>Text language</span>
                <select bind:value={textLang.current} aria-label="Text language">
                  {#each LANGUAGES as [code, name]}<option value={code}>{name}{code === textLang.base ? "" : " (translation)"}</option>{/each}
                </select>
              </label>
            {/if}
            <div class="pref"><span>Theme</span><ThemePicker gameOpen={isReady(status)} /></div>
            <label class="pref"><span>Menu sounds</span><input type="checkbox" checked={sound} onchange={() => ((sound = !sound), setSfx(sound), play("select"))} /></label>
          </div>
        {/if}
      </div>
      {#if !readOnly && status.project}<button onclick={close} title="Your changes are already saved">Close</button>{/if}
    </div>
  </header>

  <nav class="sidebar" aria-label="Pages">
    <input class="find" type="search" placeholder="Find a page (Ctrl+K)" aria-label="Find a page" bind:this={finder} bind:value={query} onkeydown={findKey} />
    <div class="rows">
      {#if found}
        {#each found as r (r.label)}{@render subject(r)}{:else}<p class="muted none">No page found.</p>{/each}
      {:else}
        {#each groups as group (group.label)}
          <h3>{group.label}</h3>
          {#each group.rows as r (r.label)}{@render subject(r)}{/each}
        {/each}
      {/if}
    </div>
  </nav>
  {#snippet subject(r: Row)}
    <button class="row-item" aria-current={r.label === row?.label} onclick={() => openRow(r)}><span class="label">{r.label}</span></button>
  {/snippet}

  {#if romExport}
    <RomExport name={status.project?.name ?? "game"} onClose={() => (romExport = false)} />
  {/if}
  {#if showTest}
    <TestOptions bind:options={testOptions} onTest={testInGame} onClose={() => (showTest = false)} />
  {/if}
  {#if guides}<GuidesDialog first={guideFor(current.id)} onClose={() => (guides = false)} />{/if}
  {#if showChanges}
    <ChangesDialog
      onClose={() => {
        showChanges = false;
        if (reverted) reverts++;
        reverted = false;
      }}
      onChanged={() => {
        reverted = true;
        saved();
      }}
      onRefresh={async () => onStatus(await appStatus())}
    />
  {/if}

  <main class="content" class:tabbed={row && row.tabs.length > 1}>
    {#if row && row.tabs.length > 1}
      <div class="sec-tabs pages" role="tablist" aria-label={row.label}>
        {#each row.tabs as [name, c] (c.id)}
          <button role="tab" aria-selected={c.id === current.id} onclick={() => pick(c)}>{name}</button>
        {/each}
      </div>
    {/if}
    <div class="view">
    {#if !isReady(status)}
      <div class="needrom">
        <h2>{pairName}</h2>
        <p class="muted">{status.check?.state === "problem" ? status.check.message : "This part of the mod is edited with its own ROM."}</p>
        <button class="primary" onclick={chooseRom}>Choose your ROM</button>
      </div>
    {:else}
    {#key `${status.pair}/${current.id}/${start}/${reverts}`}
      {#if current.kind === "graphics"}
        <GraphicsBrowser archive={current.archive} {start} {readOnly} {version} onSaved={saved} />
      {:else if current.kind === "particles"}
        <ParticlesView {readOnly} {version} onSaved={saved} />
      {:else if current.kind === "animations"}
        <AnimationsView {version} {readOnly} {start} onSaved={saved} />
      {:else if current.kind === "interface"}
        <InterfaceView screen={interfaceScreen} {readOnly} {version} onSaved={saved} />
      {:else if current.kind === "sound"}
        <SoundBrowser group={current.group} />
      {:else if current.kind === "text"}
        <TextBrowser archive={current.archive} {readOnly} {version} onSaved={saved} />
      {:else if current.kind === "textures"}
        <TextureBrowser archive={current.archive} title={current.label} {readOnly} {version} onSaved={saved} />
      {:else if current.kind === "abilities"}
        <AbilitiesView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "types"}
        <TypesView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "machines"}
        <MachinesView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "shops"}
        <ShopsView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "finds"}
        <FindsView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "templates"}
        <TemplatesView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "history"}
        <HistoryView {readOnly} onBack={saved} flush={record} />
      {:else if current.kind === "starters"}
        <StartersView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "terrains"}
        <TerrainsView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "gimmicks"}
        <GimmicksView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "models"}
        <ModelsView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "worldmap"}
        <WorldMap {readOnly} {start} onOpen={openAt} onSaved={saved} />
      {:else if current.kind === "scripts"}
        <ScriptsView {version} {readOnly} {start} onSaved={saved} />
      {:else if current.kind === "flags"}
        <FlagsView {version} onOpen={(file) => openAt("scripts", file)} />
      {:else if current.kind === "characters"}
        <CharactersView {version} {readOnly} onSaved={saved} />
      {:else if current.kind === "followers"}
        <FollowersView {version} {readOnly} {start} onSaved={saved} />
      {:else if current.kind === "cries"}
        <CryBrowser />
      {:else if current.kind === "files"}
        <FilesBrowser {version} onGo={openAt} />
      {:else if current.kind === "mod"}
        {#if current.view === "settings"}
          <ModSettings {readOnly} onSaved={saved} />
        {:else if current.view === "hooks"}
          <ModHooks {readOnly} onSaved={saved} />
        {:else if current.view === "rules"}
          <ModRules {readOnly} onSaved={saved} />
        {:else if current.view === "tables"}
          <ModTables {readOnly} onSaved={saved} />
        {:else if current.view === "translations"}
          <ModTranslations {readOnly} onSaved={saved} />
        {:else if current.view === "code"}
          <ModCode {readOnly} onSaved={saved} />
        {:else}
          <ModConflicts {readOnly} />
        {/if}
      {:else}
        <TableEditor tables={current.tables} {readOnly} {version} {start} onSaved={saved} />
      {/if}
    {/key}
    {/if}
    </div>
  </main>
</div>

<style>
  .workspace {
    display: grid;
    grid-template-columns: 15rem minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
    height: 100%;
  }
  .bar {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 0.9rem;
    min-height: 2.6rem;
    padding: 0 0.8rem;
    background: var(--panel);
    border-bottom: 2px solid var(--outline);
  }
  .bar button {
    min-height: 1.75rem;
    padding: 0.1rem 0.7rem;
    font-size: 0.85rem;
    line-height: 1.2;
    white-space: nowrap;
  }
  .bar .home {
    padding: 0 0.2rem;
    border: none;
    background: none;
    box-shadow: none;
    font-size: 1rem;
    font-weight: 800;
  }
  .bar .home:hover {
    color: var(--accent);
  }
  .where,
  .right {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    min-width: 0;
  }
  .where {
    flex: 1;
  }
  .where strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .right {
    gap: 0.45rem;
  }
  .right .tag {
    max-width: 22rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Buttons of one kind, joined. */
  .seg {
    display: flex;
    flex: none;
  }
  .seg button {
    border-radius: 0;
  }
  .seg button + button {
    margin-left: -2px;
  }
  .seg button:first-child {
    border-radius: var(--radius-s) 0 0 var(--radius-s);
  }
  .seg button:last-child {
    border-radius: 0 var(--radius-s) var(--radius-s) 0;
  }
  .seg button:hover,
  .seg button:focus-visible {
    position: relative;
  }
  .seg .on {
    position: relative;
    background: color-mix(in srgb, var(--accent) 16%, var(--panel));
    border-color: var(--accent);
  }
  .seg .changed {
    color: var(--accent);
  }
  .down {
    display: inline-block;
    margin: 0 0 0.15em 0.25em;
    border: 4px solid transparent;
    border-top-color: currentColor;
    border-bottom: 0;
    vertical-align: middle;
  }
  .prefs {
    position: relative;
  }
  .bar .gear {
    display: grid;
    place-items: center;
    width: 1.9rem;
    padding: 0;
  }
  .gear svg {
    fill: var(--panel-2);
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
  }
  .away {
    position: fixed;
    inset: 0;
    z-index: 30;
  }
  .drop {
    position: absolute;
    top: calc(100% + 0.4rem);
    right: 0;
    z-index: 31;
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    width: 19rem;
    padding: 0.9rem 1rem;
  }
  .pref {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.8rem;
    font-size: 0.9rem;
    white-space: nowrap;
  }
  .drop .pref :global(.icon) {
    width: 40px;
    min-height: 40px;
    padding: 0;
  }
  .sidebar {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: color-mix(in srgb, var(--panel) 70%, transparent);
    border-right: 2px solid var(--outline);
  }
  .find {
    flex: none;
    margin: 0.6rem 0.6rem 0.2rem;
    padding: 0.3rem 0.6rem;
    font-size: 0.85rem;
  }
  .rows {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 0.6rem 0.8rem;
  }
  .rows h3 {
    margin: 0.9rem 0 0.3rem;
    padding: 0.15rem 0.6rem;
    color: var(--faint);
    font-size: 0.72rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .none {
    padding: 0.5rem 0.6rem;
  }
  .content {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .content.tabbed {
    grid-template-rows: auto minmax(0, 1fr);
  }
  .pages {
    background: var(--panel);
  }
  .view {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .needrom {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.75rem;
    padding: 1.5rem;
  }
  .needrom h2,
  .needrom p {
    margin: 0;
  }
</style>
