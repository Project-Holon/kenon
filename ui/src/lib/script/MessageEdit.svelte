<script lang="ts">
  import { toEditText } from "../msgtokens";
  import { OWN_BANK, type Node, type ScriptDoc } from "./doc.svelte";
  import FieldEdit from "./FieldEdit.svelte";

  // The text a statement shows, edited in place.
  let { doc, node, index, open, titled }: { doc: ScriptDoc; node: Node; index: number; open: boolean; titled: boolean } = $props();

  const f = $derived(node.fields![index]);
  const own = $derived(f.number !== undefined && doc.isOwn(f));
  const mine = $derived(doc.isOwn(f));
  const text = $derived(doc.shown(f));
  const uses = $derived(open && own ? doc.messageUses(f.number!) : 1);
  const edit = $derived(text === undefined ? "" : toEditText(text));
  function another() {
    const n = doc.newMessage(edit);
    doc.edit([{ edit: "field", path: node.path, field: index, text: String(n) }], node.path);
  }
</script>

<div class="message">
  {#if titled}<span class="label">{f.label.replace(/([A-Z])/g, " $1").toLowerCase()}</span>{/if}
  {#if f.number === undefined}
    {#if f.choices?.length}
      {#each f.choices as [n, bankText] (n)}
        {@const t = mine ? doc.message(n) : (bankText ?? undefined)}
        <div class="choice">
          <span class="open">{f.choices.length > 1 ? `When ${f.text} is ${n}` : `${f.text} is ${n}`}</span>
          {#if t !== undefined && open && mine && !doc.locked}
            <textarea
              rows={Math.min(8, toEditText(t).split("\n").length)}
              value={toEditText(t)}
              aria-label="Message {n}"
              oninput={(e) => doc.setMessage(n, e.currentTarget.value)}
              onkeydown={(e) => e.stopPropagation()}
            ></textarea>
          {:else if t !== undefined}<p>{toEditText(t)}</p>{/if}
        </div>
      {/each}
    {:else}
      <span class="open">Message <code>{f.text}</code>, set while playing</span>
    {/if}
  {:else if text === undefined && !(open && own && !doc.locked && doc.canWrite(f.number))}
    <span class="bad">There is no message {f.number}.</span>
  {:else if open && own && !doc.locked}
    <textarea
      rows={Math.min(8, edit.split("\n").length)}
      value={edit}
      placeholder="New message"
      aria-label="Message {f.number}"
      oninput={(e) => doc.setMessage(f.number!, e.currentTarget.value)}
      onkeydown={(e) => e.stopPropagation()}
    ></textarea>
  {:else}
    <p>{edit}</p>
  {/if}
  {#if open}
    <div class="under">
      <FieldEdit {doc} {node} {index} open raw />
      {#if f.bank !== undefined && f.bank !== OWN_BANK && !own}<span>From text bank {f.bank}</span>{/if}
      {#if uses > 1}
        <span>Shown in {uses} places of this file</span>
        {#if !doc.locked}<button class="link" onclick={another}>Make it its own</button>{/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .message {
    margin: 0.15rem 0 0.15rem 1.1rem;
  }
  p,
  textarea {
    width: 100%;
    margin: 0;
    padding: 0.35rem 0.6rem;
    border-radius: var(--radius-s);
    border: 1px solid var(--rim);
    background: var(--panel-2);
    white-space: pre-wrap;
    font: inherit;
    color: var(--ink);
    resize: vertical;
  }
  .choice + .choice {
    margin-top: 0.25rem;
  }
  .label {
    color: var(--faint);
    font-size: 0.8rem;
  }
  .open,
  .under {
    color: var(--muted);
    font-size: 0.82rem;
  }
  .under {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem 0.8rem;
    margin-top: 0.2rem;
  }
  .bad {
    color: var(--bad);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    box-shadow: none;
    color: var(--accent);
    font-size: 0.82rem;
    text-decoration: underline;
  }
</style>
