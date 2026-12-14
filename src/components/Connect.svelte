<script lang="ts">
  import { onMount } from 'svelte'
  import { api, errMsg, type ConnectParams, type Profile, type SvError } from '../lib/api'
  import { store } from '../lib/store.svelte'
  import Modal from './Modal.svelte'

  type Auth = 'agent' | 'key_file' | 'password'
  let profiles = $state<Profile[]>([])
  let hosts = $state<string[]>([])
  let host = $state('')
  let user = $state('')
  let port = $state('')
  let authType = $state<Auth>('agent')
  let keyPath = $state('')
  let passphrase = $state('')
  let password = $state('')
  let useSudo = $state(true)
  let sudoPass = $state('')
  let remember = $state(true)
  let busy = $state(false)
  let error = $state('')
  let unknown = $state<SvError | null>(null)

  onMount(async () => {
    try { profiles = await api.loadProfiles() } catch { /* sin perfiles */ }
    try { hosts = await api.sshHosts() } catch { /* sin ~/.ssh/config */ }
    if (store.prefill) {
      load(store.prefill)
      store.prefill = null
      error = 'Conexión perdida. Por seguridad las contraseñas no se conservan: vuelve a introducirlas.'
    }
  })

  function load(p: Profile) {
    host = p.host; user = p.user ?? ''; port = p.port?.toString() ?? ''
    authType = p.authType; keyPath = p.keyPath ?? ''
    useSudo = p.sudo !== 'none'
    password = ''; passphrase = ''; sudoPass = ''; error = ''
  }

  async function submit(acceptNew = false) {
    error = ''
    if (!host.trim()) { error = 'Escribe el servidor o el alias.'; return }
    if (authType === 'key_file' && !keyPath.trim()) { error = 'Indica la ruta del archivo de llave.'; return }
    if (authType === 'password' && !password) { error = 'Escribe la contraseña.'; return }

    const auth: ConnectParams['auth'] =
      authType === 'password' ? { type: 'password', password }
      : authType === 'key_file' ? { type: 'key_file', path: keyPath.trim(), passphrase: passphrase || undefined }
      : { type: 'agent' }
    // Contraseña de sudo: la indicada o, si entras con contraseña, la misma.
    const sudoPw = useSudo ? (sudoPass || (authType === 'password' ? password : '')) : ''
    const sudo = !useSudo ? 'none' : sudoPw ? 'password' : 'no_password'

    busy = true
    try {
      await store.connect({
        host: host.trim(), port: port ? Number(port) : undefined, user: user.trim() || undefined,
        auth, sudo, sudo_password: sudoPw || undefined, accept_new_host: acceptNew,
      })
      if (remember) {
        const name = host.trim()
        const p: Profile = {
          name, host: name, port: port ? Number(port) : undefined, user: user.trim() || undefined,
          authType, keyPath: keyPath.trim() || undefined, sudo,
        }
        profiles = [p, ...profiles.filter((x) => x.name !== p.name)]
        api.saveProfiles(profiles).catch(() => {})
      }
      password = ''; passphrase = ''; sudoPass = ''
    } catch (e) {
      const se = e as SvError
      if (se?.kind === 'unknown_host_key') unknown = se
      else error = errMsg(e)
    } finally {
      busy = false
    }
  }

  function removeProfile(p: Profile) {
    profiles = profiles.filter((x) => x !== p)
    api.saveProfiles(profiles).catch(() => {})
  }
</script>

<main class="connect">
  <section class="card login">
    <div class="brand"><span class="logo">⚙</span><div><h1>Supervisor GUI</h1><p>Conéctate a tu servidor para gestionar supervisord</p></div></div>

    {#if profiles.length}
      <div class="profiles-title">Conexiones guardadas</div>
      <div class="profiles">
        {#each profiles as p (p.name)}
          <div class="chip">
            <button type="button" class="chip-main" onclick={() => load(p)} title="{p.user ?? ''}@{p.host}">{p.name}</button>
            <button type="button" class="chip-x" onclick={() => removeProfile(p)} aria-label="Borrar conexión guardada">✕</button>
          </div>
        {/each}
      </div>
    {/if}

    <form onsubmit={(e) => { e.preventDefault(); submit() }}>
      <h3 class="step"><i>1</i> Servidor</h3>
      <label>Dirección o alias
        <input list="ssh-hosts" bind:value={host} placeholder="203.0.113.10  ·  midominio.com  ·  alias de ~/.ssh/config" autocomplete="off" />
        <datalist id="ssh-hosts">{#each hosts as h}<option value={h}></option>{/each}</datalist>
      </label>
      <div class="row">
        <label class="grow">Usuario <span class="opt">(opcional)</span>
          <input bind:value={user} placeholder="vacío = el de tu ~/.ssh/config" autocomplete="off" />
        </label>
        <label class="w-port">Puerto
          <input bind:value={port} inputmode="numeric" placeholder="22" />
        </label>
      </div>

      <h3 class="step"><i>2</i> Cómo inicias sesión</h3>
      <div class="opts">
        <label class="opt-card" class:on={authType === 'agent'}>
          <input type="radio" bind:group={authType} value="agent" />
          <span><b>Mi llave SSH (automático)</b><small>Usa tu ssh-agent y las llaves de ~/.ssh. Lo más cómodo si ya te conectas con <code>ssh</code>.</small></span>
        </label>
        <label class="opt-card" class:on={authType === 'key_file'}>
          <input type="radio" bind:group={authType} value="key_file" />
          <span><b>Archivo de llave privada</b><small>Elige tú el archivo. Necesario si la llave tiene passphrase.</small></span>
        </label>
        {#if authType === 'key_file'}
          <div class="opt-fields">
            <label>Ruta del archivo<input bind:value={keyPath} placeholder="~/.ssh/id_ed25519" autocomplete="off" /></label>
            <label>Passphrase <span class="opt">(si la llave la tiene)</span><input type="password" bind:value={passphrase} autocomplete="off" /></label>
          </div>
        {/if}
        <label class="opt-card" class:on={authType === 'password'}>
          <input type="radio" bind:group={authType} value="password" />
          <span><b>Contraseña</b><small>Usuario y contraseña del servidor.</small></span>
        </label>
        {#if authType === 'password'}
          <div class="opt-fields">
            <label>Contraseña<input type="password" bind:value={password} autocomplete="off" /></label>
          </div>
        {/if}
      </div>

      <h3 class="step"><i>3</i> Permisos en el servidor</h3>
      <label class="check"><input type="checkbox" bind:checked={useSudo} />
        <span>Usar <code>sudo</code> <small>(actívalo si en el servidor necesitas <code>sudo supervisorctl</code>)</small></span>
      </label>
      {#if useSudo}
        <label class="indent">Contraseña de sudo
          <input type="password" bind:value={sudoPass} autocomplete="off"
            placeholder={authType === 'password' ? 'vacío = la misma contraseña de inicio de sesión' : 'vacío si sudo no te la pide'} />
          <small class="hint">Solo se envía a <code>sudo</code> cuando el servidor la pide. No se guarda en ningún sitio.</small>
        </label>
      {/if}

      {#if error}<div class="error">{error}</div>{/if}
      <button class="primary" disabled={busy}>{busy ? 'Conectando…' : 'Conectar'}</button>
      <label class="check save"><input type="checkbox" bind:checked={remember} /> Recordar esta conexión <small>(sin contraseñas)</small></label>
    </form>
  </section>
</main>

{#if unknown}
  <Modal title="Servidor desconocido" onclose={() => (unknown = null)}>
    <p>Es la primera vez que te conectas a <b>{host}</b>. Comprueba que esta huella coincide con la del servidor antes de continuar:</p>
    <pre class="output">{unknown.algorithm}{'\n'}{unknown.fingerprint}</pre>
    {#snippet footer()}
      <button onclick={() => (unknown = null)}>Cancelar</button>
      <button class="primary" onclick={() => { unknown = null; submit(true) }}>Confiar y conectar</button>
    {/snippet}
  </Modal>
{/if}
