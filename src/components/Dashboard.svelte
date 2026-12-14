<script lang="ts">
  import { api } from '../lib/api'
  import { store } from '../lib/store.svelte'
  import { dur, kb, pct } from '../lib/format'
  import Spark from './Spark.svelte'
  import WorkerTable from './WorkerTable.svelte'
  import WorkerDrawer from './WorkerDrawer.svelte'
  import NewWorker from './NewWorker.svelte'
  import Settings from './Settings.svelte'
  import Modal from './Modal.svelte'
  import LogViewer from './LogViewer.svelte'

  let menu = $state(false)
  let showNew = $state(false)
  let showSettings = $state(false)
  let showMainLog = $state(false)
  let confirm = $state<null | 'reload' | 'service'>(null)

  const s = $derived(store.snap?.server)
  const memUsed = $derived(s ? s.memTotalKb - s.memAvailableKb : 0)
  const memPct = $derived(s && s.memTotalKb ? (memUsed / s.memTotalKb) * 100 : 0)
  const diskPct = $derived(s && s.diskTotalKb ? (s.diskUsedKb / s.diskTotalKb) * 100 : 0)
  const counts = $derived.by(() => {
    const c = { total: 0, running: 0, bad: 0 }
    for (const p of store.snap?.processes ?? []) {
      c.total++
      if (p.state === 'RUNNING') c.running++
      else if (['FATAL', 'BACKOFF', 'EXITED', 'UNKNOWN'].includes(p.state)) c.bad++
    }
    return c
  })
  const toneOf = (v: number) => (v > 90 ? 'bad' : v > 75 ? 'warn' : 'ok')

  async function doConfirm() {
    const what = confirm
    confirm = null
    if (what === 'reload') await store.run('srv', 'supervisorctl reload', api.reload)
    if (what === 'service') await store.run('srv', 'Reiniciar servicio', api.restartService)
  }
</script>

<svelte:window onclick={() => (menu = false)} />

<div class="app">
  <header class="topbar">
    <div class="who">
      <span class="dot {store.lost ? 'bad' : 'ok'}"></span>
      <b>{store.label}</b>
      {#if s}<span class="muted">· {s.hostname} · {s.kernel}</span>{/if}
      {#if store.version}<span class="muted">· supervisor {store.version}</span>{/if}
    </div>
    <div class="actions">
      <select class="compact" value={store.interval} onchange={(e) => store.setInterval(Number(e.currentTarget.value))} title="Frecuencia de actualización">
        <option value={2000}>2 s</option><option value={3000}>3 s</option><option value={5000}>5 s</option><option value={10000}>10 s</option><option value={30000}>30 s</option>
      </select>
      <button class="primary" onclick={() => (showNew = true)}>＋ Nuevo worker</button>
      <div class="menu-wrap">
        <button onclick={(e) => { e.stopPropagation(); menu = !menu }} aria-label="Menú del servidor">⋯</button>
        {#if menu}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="menu" onclick={(e) => e.stopPropagation()}>
            <button onclick={() => { menu = false; showMainLog = true }}>Log de supervisord</button>
            <button onclick={() => { menu = false; store.run('srv', 'Iniciar todos', () => api.action('all', 'start')) }}>Iniciar todos</button>
            <button onclick={() => { menu = false; store.run('srv', 'Detener todos', () => api.action('all', 'stop')) }}>Detener todos</button>
            <button onclick={() => { menu = false; store.run('srv', 'Reiniciar todos', () => api.action('all', 'restart')) }}>Reiniciar todos</button>
            <hr />
            <button onclick={() => { menu = false; confirm = 'reload' }}>supervisorctl reload…</button>
            <button class="danger" onclick={() => { menu = false; confirm = 'service' }}>Reiniciar servicio supervisor…</button>
            <hr />
            <button onclick={() => { menu = false; showSettings = true }}>Ajustes del servidor</button>
            <button onclick={() => store.disconnect()}>Desconectar</button>
          </div>
        {/if}
      </div>
    </div>
  </header>

  {#if store.lost}
    <div class="banner">
      <span>Conexión perdida con el servidor.</span>
      <button onclick={() => store.reconnect()}>Reconectar</button>
      <button onclick={() => store.disconnect()}>Volver al inicio</button>
    </div>
  {/if}
  {#if store.snap?.supervisorError}
    <div class="banner warn"><span>supervisorctl no responde:</span> <code>{store.snap.supervisorError}</code></div>
  {/if}

  <section class="stats">
    <div class="stat">
      <div class="k">CPU</div>
      <div class="v">{pct(s?.cpuPercent, 0)} <small>{s?.cores ?? '–'} núcleos</small></div>
      <Spark data={store.srv.cpu} max={100} />
    </div>
    <div class="stat">
      <div class="k">Memoria</div>
      <div class="v">{pct(memPct, 0)} <small>{kb(memUsed)} / {kb(s?.memTotalKb)}</small></div>
      <div class="bar"><i class={toneOf(memPct)} style="width:{memPct}%"></i></div>
      <Spark data={store.srv.mem} max={100} color="var(--accent2)" height={18} />
    </div>
    <div class="stat">
      <div class="k">Disco (/)</div>
      <div class="v">{pct(diskPct, 0)} <small>{kb(s?.diskUsedKb)} / {kb(s?.diskTotalKb)}</small></div>
      <div class="bar"><i class={toneOf(diskPct)} style="width:{diskPct}%"></i></div>
      {#if s?.swapTotalKb}<small class="muted">Swap {kb(s.swapTotalKb - s.swapFreeKb)} / {kb(s.swapTotalKb)}</small>{/if}
    </div>
    <div class="stat">
      <div class="k">Carga</div>
      <div class="v">{s ? s.load[0].toFixed(2) : '–'} <small>{s ? `${s.load[1].toFixed(2)} · ${s.load[2].toFixed(2)}` : ''}</small></div>
      <Spark data={store.srv.load} max={Math.max(1, s?.cores ?? 1)} color="var(--warn)" />
    </div>
    <div class="stat">
      <div class="k">Workers</div>
      <div class="v">{counts.running}<small> / {counts.total} en marcha</small></div>
      <small class:bad-t={counts.bad > 0} class="muted">{counts.bad ? `${counts.bad} con problemas` : 'Todo en orden'}</small>
      <small class="muted">Uptime {s ? dur(s.uptimeSecs) : '–'}</small>
    </div>
  </section>

  <WorkerTable />
</div>

{#if store.selected}<WorkerDrawer name={store.selected} onclose={() => (store.selected = null)} />{/if}
{#if showNew}<NewWorker onclose={() => (showNew = false)} />{/if}
{#if showSettings}<Settings onclose={() => (showSettings = false)} />{/if}
{#if showMainLog}
  <Modal title="Log de supervisord" onclose={() => (showMainLog = false)} wide>
    <LogViewer height="60vh" />
  </Modal>
{/if}
{#if confirm}
  <Modal title={confirm === 'reload' ? 'Recargar supervisord' : 'Reiniciar servicio supervisor'} onclose={() => (confirm = null)}>
    <p>
      {#if confirm === 'reload'}
        Se ejecutará <code>supervisorctl reload</code>: supervisord se reinicia y <b>todos los workers se detienen y vuelven a arrancar</b>.
      {:else}
        Se ejecutará <code>systemctl restart {store.config?.service}</code>. <b>Todos los workers se reiniciarán</b> y habrá un corte breve.
      {/if}
    </p>
    {#snippet footer()}
      <button onclick={() => (confirm = null)}>Cancelar</button>
      <button class="primary danger" onclick={doConfirm}>Continuar</button>
    {/snippet}
  </Modal>
{/if}
