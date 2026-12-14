<script lang="ts">
  import type { Snippet } from 'svelte'
  let { title, onclose, wide = false, children, footer }: {
    title: string; onclose: () => void; wide?: boolean; children: Snippet; footer?: Snippet
  } = $props()
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="modal" class:wide role="dialog" aria-modal="true" aria-label={title}>
    <header><h2>{title}</h2><button class="icon" onclick={onclose} aria-label="Cerrar">✕</button></header>
    <div class="body">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>
