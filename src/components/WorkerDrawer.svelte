<script lang="ts">
  import { api, type ConfigFile, errMsg } from '../lib/api'
  import { store } from '../lib/store.svelte'
  import { kb, pct, STATE_LABEL, stateTone } from '../lib/format'
  import { replaceSection } from '../lib/conf'
  import Spark from './Spark.svelte'
  import LogViewer from './LogViewer.svelte'
  import Modal from './Modal.svelte'

  let { name, onclose }: { name: string; onclose: () => void } = $props()
  let tab = $state<'overview' | 'logs' | 'config'>('overview')
  const p = $derived(store.snap?.processes.find((x) => x.name === name))
  // Nombre del [program:x] que define este proceso. Se resuelve al leer la configuración,
  // porque en grupos o con numprocs el nombre del proceso no coincide con el del programa.
  let program = $state('')
  const candidates = () => {
    const proc = name.split(':').pop() ?? name
    return [...new Set([name.split(':')[0], proc, proc.replace(/_\d+$/, '')])]
  }
  const h = $derived(store.hist[name])

  let file = $state<ConfigFile | null>(null)
  let section = $state('')
  let loadErr = $state('')
  let newName = $state('')
  let confirmDelete = $state(false)
  let saving = $state(false)

  async function loadConf() {
    loadErr = ''
    try {
      const files = await api.listConfigs()
      let found: ConfigFile | undefined
      for (const c of candidates()) {
        found = files.find((f) => f.workers.some((w) => w.name === c))
        if (found) { program = c; break }
      }
      file = found ?? null
      const w = file?.workers.find((w) => w.name === program)
      section = w?.section ?? ''
      newName = program
      if (!file) {
        loadErr =
          `No se encontró ${candidates().map((c) => `[program:${c}]`).join(' ni ')} en los ` +
          `${files.length} archivo(s) de configuración que lee supervisord:\n` +
          (files.map((f) => '• ' + f.path).join('\n') || '(ninguno)')
      }
    } catch (e) { loadErr = errMsg(e) }
  }
  $effect(() => { if (tab === 'config' && !file) loadConf() })
  $effect(() => { name; file = null; program = name.split(':')[0] })

  async function save() {
    if (!file) return
    saving = true
    const ok = await store.run('cfg', `Guardar ${program}`, () => api.saveConfig(file!.path, replaceSection(file!.content, program, section)))
    saving = false
    if (ok) { file = null; loadConf() }
  }
  async function rename() {
    const ok = await store.run('cfg', `Renombrar ${program}`, () => api.renameWorker(program, newName.trim()))
    if (ok) onclose()
  }
  async function remove() {
    confirmDelete = false
    const ok = await store.run('cfg', `Eliminar ${program}`, () => api.deleteWorker(program))
    if (ok) onclose()
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && !confirmDelete && onclose()} />
<aside class="drawer">
  <header>
    <div>
      <h2>{name}</h2>
      {#if p}<span class="pill {stateTone(p.state)}">{STATE_LABEL[p.state] ?? p.state}</span> <small class="muted">{p.detail}</small>{/if}
    </div>
    <button class="icon" onclick={onclose} aria-label="Cerrar">✕</button>
  </header>

  <div class="drawer-actions">
    <button disabled={!!store.busy[name]} onclick={() => store.act(name, 'start')}>▶ Iniciar</button>
    <button disabled={!!store.busy[name]} onclick={() => store.act(name, 'restart')}>↻ Reiniciar</button>
    <button disabled={!!store.busy[name]} onclick={() => store.act(name, 'stop')}>■ Detener</button>
    <button disabled={!!store.busy[name]} onclick={() => store.act(name, 'clear')} title="Vacía los ficheros de log">Limpiar logs</button>
  </div>

  <nav class="tabs">
    <button class:on={tab === 'overview'} onclick={() => (tab = 'overview')}>Resumen</button>
    <button class:on={tab === 'logs'} onclick={() => (tab = 'logs')}>Logs</button>
    <button class:on={tab === 'config'} onclick={() => (tab = 'config')}>Configuración</button>
  </nav>

  <div class="drawer-body">
    {#if tab === 'overview'}
      {#if p}
        <div class="kv">
          <div><span>PID</span><b>{p.pid ?? '—'}</b></div>
          <div><span>Activo</span><b>{p.uptime ?? '—'}</b></div>
          <div><span>CPU</span><b>{pct(p.cpuPercent)}</b></div>
          <div><span>Memoria (RSS)</span><b>{kb(p.rssKb)}</b></div>
          <div><span>Hilos</span><b>{p.threads ?? '—'}</b></div>
          <div><span>Procesos hijos</span><b>{p.children ?? '—'}</b></div>
        </div>
        <h3>CPU <small class="muted">(% de un núcleo, incluye hijos)</small></h3>
        <Spark data={h?.cpu ?? []} height={64} />
        <h3>Memoria</h3>
        <Spark data={h?.mem ?? []} color="var(--accent2)" height={64} />
      {:else}
        <p class="muted">El proceso ya no existe.</p>
      {/if}
    {:else if tab === 'logs'}
      <LogViewer {name} height="calc(100vh - 250px)" />
    {:else}
      {#if loadErr}<div class="error">{loadErr}</div>{/if}
      {#if file}
        <p class="muted small">{file.path}</p>
        <textarea class="mono editor" bind:value={section} spellcheck="false" rows="14"></textarea>
        <div class="row end"><button class="primary" disabled={saving} onclick={save}>{saving ? 'Aplicando…' : 'Guardar y aplicar'}</button></div>
        <hr />
        <h3>Renombrar</h3>
        <div class="row">
          <input class="grow" bind:value={newName} />
          <button disabled={!newName.trim() || newName.trim() === program} onclick={rename}>Renombrar</button>
        </div>
        <p class="muted small">Detiene el worker, cambia <code>[program:…]</code> (y el fichero si se llama igual) y lo vuelve a iniciar si estaba en marcha.</p>
        <hr />
        <h3>Zona peligrosa</h3>
        <button class="danger" onclick={() => (confirmDelete = true)}>Eliminar worker</button>
      {:else if !loadErr}
        <p class="muted">Cargando configuración…</p>
      {/if}
    {/if}
  </div>
</aside>

{#if confirmDelete}
  <Modal title="Eliminar worker" onclose={() => (confirmDelete = false)}>
    <p>Se detendrá <b>{program}</b> y se eliminará su configuración. Se conserva una copia <code>.bak</code> en el servidor.</p>
    {#snippet footer()}
      <button onclick={() => (confirmDelete = false)}>Cancelar</button>
      <button class="primary danger" onclick={remove}>Eliminar</button>
    {/snippet}
  </Modal>
{/if}
