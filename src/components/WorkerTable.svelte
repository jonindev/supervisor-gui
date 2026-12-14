<script lang="ts">
  import { store } from '../lib/store.svelte'
  import { kb, pct, STATE_LABEL, stateTone } from '../lib/format'
  import type { ProcessInfo } from '../lib/api'
  import Spark from './Spark.svelte'

  let q = $state('')
  let stateFilter = $state<'all' | 'running' | 'stopped' | 'bad'>('all')
  let sortKey = $state<'name' | 'cpu' | 'mem' | 'state'>('name')
  let asc = $state(true)

  const match = (p: ProcessInfo) => {
    if (q && !p.name.toLowerCase().includes(q.toLowerCase())) return false
    if (stateFilter === 'running') return p.state === 'RUNNING'
    if (stateFilter === 'stopped') return p.state === 'STOPPED' || p.state === 'EXITED'
    if (stateFilter === 'bad') return ['FATAL', 'BACKOFF', 'UNKNOWN'].includes(p.state)
    return true
  }
  const rows = $derived.by(() => {
    const r = (store.snap?.processes ?? []).filter(match)
    const v = (p: ProcessInfo) =>
      sortKey === 'cpu' ? (p.cpuPercent ?? -1) : sortKey === 'mem' ? (p.rssKb ?? -1) : sortKey === 'state' ? p.state : p.name
    r.sort((a, b) => (v(a) < v(b) ? -1 : v(a) > v(b) ? 1 : 0) * (asc ? 1 : -1))
    return r
  })
  function sort(k: typeof sortKey) {
    if (sortKey === k) asc = !asc
    else { sortKey = k; asc = k === 'name' || k === 'state' }
  }
  const arrow = (k: string) => (sortKey === k ? (asc ? ' ▲' : ' ▼') : '')
  const cores = $derived(store.snap?.server.cores ?? 1)
</script>

<section class="workers">
  <div class="toolbar">
    <input class="search" placeholder="Buscar worker…" bind:value={q} />
    <div class="seg small">
      <button class:on={stateFilter === 'all'} onclick={() => (stateFilter = 'all')}>Todos</button>
      <button class:on={stateFilter === 'running'} onclick={() => (stateFilter = 'running')}>En marcha</button>
      <button class:on={stateFilter === 'stopped'} onclick={() => (stateFilter = 'stopped')}>Detenidos</button>
      <button class:on={stateFilter === 'bad'} onclick={() => (stateFilter = 'bad')}>Con fallos</button>
    </div>
  </div>

  <div class="table-wrap">
    <table>
      <thead>
        <tr>
          <th class="sortable" onclick={() => sort('state')}>Estado{arrow('state')}</th>
          <th class="sortable" onclick={() => sort('name')}>Nombre{arrow('name')}</th>
          <th>PID</th><th>Activo</th>
          <th class="sortable" onclick={() => sort('cpu')}>CPU{arrow('cpu')}</th>
          <th class="sortable" onclick={() => sort('mem')}>Memoria{arrow('mem')}</th>
          <th></th><th class="right">Acciones</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as p (p.name)}
          {@const run = p.state === 'RUNNING'}
          {@const busy = !!store.busy[p.name]}
          <tr class:sel={store.selected === p.name} onclick={() => (store.selected = p.name)}>
            <td><span class="pill {stateTone(p.state)}" title={p.detail}>{STATE_LABEL[p.state] ?? p.state}</span></td>
            <td class="name">{p.name}{#if p.children}<small class="muted"> +{p.children} hijos</small>{/if}</td>
            <td class="mono">{p.pid ?? '—'}</td>
            <td>{p.uptime ?? '—'}</td>
            <td class="num">
              {pct(p.cpuPercent)}
              <div class="bar mini"><i class="ok" style="width:{Math.min(100, (p.cpuPercent ?? 0) / cores)}%"></i></div>
            </td>
            <td class="num">{kb(p.rssKb)}</td>
            <td class="spark">{#if store.hist[p.name]}<Spark data={store.hist[p.name].cpu} height={20} />{/if}</td>
            <td class="right" onclick={(e) => e.stopPropagation()}>
              <div class="btns">
                {#if run}
                  <button disabled={busy} onclick={() => store.act(p.name, 'restart')} title="Reiniciar">↻</button>
                  <button disabled={busy} onclick={() => store.act(p.name, 'stop')} title="Detener">■</button>
                {:else}
                  <button disabled={busy} onclick={() => store.act(p.name, 'start')} title="Iniciar">▶</button>
                {/if}
              </div>
            </td>
          </tr>
        {:else}
          <tr><td colspan="8" class="empty">{store.snap ? 'No hay workers que coincidan.' : 'Cargando…'}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>
