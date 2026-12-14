<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte'
  import { api, errMsg } from '../lib/api'

  let { name = null, height = '100%' }: { name?: string | null; height?: string } = $props()
  let stderr = $state(false)
  let live = $state(true)
  let bytes = $state(30000)
  let filter = $state('')
  let text = $state('')
  let err = $state('')
  let box: HTMLPreElement
  let stick = true
  let timer: ReturnType<typeof setTimeout> | undefined
  let alive = true
  let busy = false

  const lines = $derived.by(() => {
    const l = text.split('\n')
    if (l.length > 1) l.shift() // la primera línea suele estar cortada
    const f = filter.trim().toLowerCase()
    return f ? l.filter((x) => x.toLowerCase().includes(f)) : l
  })

  async function load() {
    if (busy) return
    busy = true
    try {
      text = name ? await api.tail(name, stderr, bytes) : await api.mainLog(bytes)
      err = ''
      await tick()
      if (stick && box) box.scrollTop = box.scrollHeight
    } catch (e) { err = errMsg(e) }
    busy = false
  }
  async function loop() {
    if (!alive) return
    if (live && !document.hidden) await load()
    timer = setTimeout(loop, 2000)
  }
  onMount(() => { load().then(loop) })
  onDestroy(() => { alive = false; clearTimeout(timer) })
  $effect(() => { stderr; bytes; name; load() })
  const onScroll = () => { stick = box.scrollHeight - box.scrollTop - box.clientHeight < 24 }
  const copy = () => navigator.clipboard?.writeText(lines.join('\n'))
</script>

<div class="logv" style="height:{height}">
  <div class="logbar">
    {#if name}
      <div class="seg small">
        <button class:on={!stderr} onclick={() => (stderr = false)}>stdout</button>
        <button class:on={stderr} onclick={() => (stderr = true)}>stderr</button>
      </div>
    {/if}
    <input class="grow" placeholder="Filtrar…" bind:value={filter} />
    <select bind:value={bytes} title="Cantidad a leer">
      <option value={10000}>10 KB</option><option value={30000}>30 KB</option>
      <option value={100000}>100 KB</option><option value={400000}>400 KB</option>
    </select>
    <label class="check"><input type="checkbox" bind:checked={live} /> En vivo</label>
    <button onclick={load}>Recargar</button>
    <button onclick={copy}>Copiar</button>
  </div>
  {#if err}<div class="error">{err}</div>{/if}
  <pre class="log" bind:this={box} onscroll={onScroll}>{lines.join('\n')}</pre>
</div>
