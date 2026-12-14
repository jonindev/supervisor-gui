<script lang="ts">
  import { api, errMsg, type SupervisorConfig } from '../lib/api'
  import { store } from '../lib/store.svelte'
  import Modal from './Modal.svelte'
  let { onclose }: { onclose: () => void } = $props()
  let cfg = $state<SupervisorConfig>({ ...store.config! })
  let err = $state('')
  async function save() {
    try { await api.setConfig(cfg); store.config = { ...cfg }; store.toast('ok', 'Ajustes guardados'); store.refresh().catch(() => {}); onclose() }
    catch (e) { err = errMsg(e) }
  }
</script>

<Modal title="Ajustes del servidor" {onclose}>
  <label>Comando supervisorctl<input bind:value={cfg.ctl} placeholder="supervisorctl -c /etc/supervisor/supervisord.conf" /></label>
  <label>Directorio de configuración de programas<input bind:value={cfg.confDir} /></label>
  <div class="row">
    <label class="grow">Extensión<input bind:value={cfg.ext} /></label>
    <label class="grow">Servicio systemd<input bind:value={cfg.service} /></label>
  </div>
  {#if err}<div class="error">{err}</div>{/if}
  {#snippet footer()}
    <button onclick={onclose}>Cancelar</button><button class="primary" onclick={save}>Guardar</button>
  {/snippet}
</Modal>
