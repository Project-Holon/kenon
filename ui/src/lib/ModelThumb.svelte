<script lang="ts">
  // A small picture of a model (modelThumbs.ts), empty until it is drawn.
  import { modelPicture } from "./modelThumbs";
  import type { Listed } from "./modelView";

  let { arc, model, version }: { arc: number; model: Listed; version: number } = $props();
  let picture = $state("");
  $effect(() => modelPicture(arc, model, version, (p) => (picture = p)));
</script>

<span class="thumb">{#if picture}<img src={picture} alt="" />{/if}</span>

<style>
  .thumb {
    flex: none;
    width: 48px;
    height: 48px;
    border-radius: 6px;
    background: #8fa3b8;
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
