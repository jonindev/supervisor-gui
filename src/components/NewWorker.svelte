<script lang="ts">
  import { api } from '../lib/api'
  import { store } from '../lib/store.svelte'
  import { emptyForm, formToBody } from '../lib/conf'
  import Modal from './Modal.svelte'

  let { onclose }: { onclose: () => void } = $props()
  let f = $state(emptyForm())
  let raw = $state(false)
  let rawText = $state('')
  let saving = $state(false)
  const valid = $derived(/^[A-Za-z0-9_.-]+$/.test(f.name) && (raw ? rawText.includes('command') : f.command.trim() !== ''))

  function toggleRaw() {
    if (!raw) rawText = formToBody(f)
    raw = !raw
  }
  async function create() {
    saving = true
    const ok = await store.run('new', `Crear ${f.name}`, () => api.createWorker(f.name, raw ? rawText : formToBody(f)))
    saving = false
    if (ok) onclose()
  }
</script>

<Modal title="Nuevo worker" {onclose} wide>
  <label>Nombre<input bind:value={f.name} placeholder="mi-worker" /></label>
  {#if !raw}
    <label>Comando<input bind:value={f.command} placeholder="/usr/bin/python3 /srv/app/worker.py" /></label>
    <div class="row">
      <label class="grow">Directorio<input bind:value={f.directory} placeholder="/srv/app" /></label>
      <label class="grow">Usuario<input bind:value={f.user} placeholder="www-data" /></label>
      <label class="w-port">Procesos<input type="number" min="1" bind:value={f.numprocs} /></label>
    </div>
    <div class="row">
      <label class="grow">Reinicio automático
        <select bind:value={f.autorestart}><option value="true">Siempre</option><option value="unexpected">Si sale con error</option><option value="false">Nunca</option></select>
      </label>
      <label class="check pad"><input type="checkbox" bind:checked={f.autostart} /> Iniciar al arrancar supervisord</label>
    </div>
    <div class="row">
      <label class="grow">Log stdout<input bind:value={f.stdout} placeholder="/var/log/supervisor/{f.name || 'nombre'}.out.log" /></label>
      <label class="grow">Log stderr<input bind:value={f.stderr} placeholder="/var/log/supervisor/{f.name || 'nombre'}.err.log" /></label>
    </div>
    <label>Variables de entorno<input bind:value={f.environment} placeholder='APP_ENV="prod",DEBUG="0"' /></label>
    <label>Opciones adicionales (una por línea)<textarea rows="3" bind:value={f.extra} placeholder="stopsignal=TERM&#10;stopwaitsecs=30"></textarea></label>
  {:else}
    <label>Contenido de la sección (sin la cabecera [program:…])
      <textarea class="mono" rows="14" bind:value={rawText} spellcheck="false"></textarea>
    </label>
  {/if}
  {#snippet footer()}
    <button class="link" onclick={toggleRaw}>{raw ? 'Formulario' : 'Editar como texto'}</button>
    <span class="grow"></span>
    <button onclick={onclose}>Cancelar</button>
    <button class="primary" disabled={!valid || saving} onclick={create}>{saving ? 'Creando…' : 'Crear y aplicar'}</button>
  {/snippet}
</Modal>
