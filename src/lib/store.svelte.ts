import {
  api, errMsg, type Action, type ConnectInfo, type ConnectParams, type Profile, type Snapshot, type SupervisorConfig,
} from './api'

export interface Toast { id: number; kind: 'ok' | 'err'; text: string }
const HIST = 90
const push = (a: number[], v: number | null | undefined) => {
  if (v == null || Number.isNaN(v)) return
  a.push(v)
  if (a.length > HIST) a.shift()
}

class Store {
  connected = $state(false)
  label = $state('')
  version = $state<string | undefined>()
  config = $state<SupervisorConfig | null>(null)
  snap = $state<Snapshot | null>(null)
  hist = $state<Record<string, { cpu: number[]; mem: number[] }>>({})
  srv = $state({ cpu: [] as number[], mem: [] as number[], load: [] as number[] })
  toasts = $state<Toast[]>([])
  output = $state<{ title: string; text: string } | null>(null)
  lost = $state(false)
  interval = $state(3000)
  selected = $state<string | null>(null)
  busy = $state<Record<string, boolean>>({})
  /** Datos (sin secretos) para rellenar el formulario cuando hay que reautenticar. */
  prefill = $state<Profile | null>(null)

  private timer: ReturnType<typeof setTimeout> | undefined
  private fails = 0
  /** Parámetros de la conexión SIN credenciales: contraseñas y passphrase nunca se conservan. */
  private params: ConnectParams | null = null
  private needsSecret = false
  private nextId = 1

  async connect(params: ConnectParams): Promise<ConnectInfo> {
    const info = await api.connect(params)
    this.needsSecret =
      params.auth.type === 'password' || (params.auth.type === 'key_file' && !!params.auth.passphrase) || params.sudo === 'password'
    this.params = {
      ...params,
      auth: params.auth.type === 'agent' ? params.auth
        : params.auth.type === 'key_file' ? { type: 'key_file', path: params.auth.path }
        : { type: 'password', password: '' },
      sudo_password: undefined,
    }
    this.label = info.label
    this.version = info.detected.version
    this.config = info.detected.config
    this.snap = null
    this.hist = {}
    this.srv = { cpu: [], mem: [], load: [] }
    this.selected = null
    this.lost = false
    this.fails = 0
    this.connected = true
    this.schedule(0)
    return info
  }

  async reconnect() {
    if (!this.params) return
    if (this.needsSecret) {
      // No guardamos credenciales: se vuelven a pedir en el formulario de conexión.
      const p = this.params
      this.prefill = {
        name: p.host, host: p.host, port: p.port, user: p.user, sudo: p.sudo,
        authType: p.auth.type, keyPath: p.auth.type === 'key_file' ? p.auth.path : undefined,
      }
      await this.disconnect()
      return
    }
    try {
      await this.connect({ ...this.params, accept_new_host: false })
      this.toast('ok', 'Reconectado')
    } catch (e) {
      this.toast('err', errMsg(e))
    }
  }

  async disconnect() {
    clearTimeout(this.timer)
    this.connected = false
    this.snap = null
    this.params = null
    try { await api.disconnect() } catch { /* ya cerrada */ }
  }

  setInterval(ms: number) {
    this.interval = ms
    if (this.connected && !this.lost) this.schedule(ms)
  }

  private schedule(ms: number) {
    clearTimeout(this.timer)
    this.timer = setTimeout(() => this.tick(), ms)
  }

  async refresh() {
    if (!this.connected) return
    try {
      const s = await api.snapshot()
      this.fails = 0
      this.lost = false
      this.ingest(s)
    } catch (e) {
      this.fails++
      if (this.fails >= 2) this.lost = true
      throw e
    }
  }

  private async tick() {
    if (!this.connected) return
    if (document.hidden) return this.schedule(this.interval) // ventana oculta: no consultar
    try { await this.refresh() } catch { /* se refleja en `lost` */ }
    if (this.connected && !this.lost) this.schedule(this.interval)
  }

  private ingest(s: Snapshot) {
    this.snap = s
    const sv = s.server
    push(this.srv.cpu, sv.cpuPercent)
    push(this.srv.mem, sv.memTotalKb ? ((sv.memTotalKb - sv.memAvailableKb) / sv.memTotalKb) * 100 : null)
    push(this.srv.load, sv.load[0])
    const alive = new Set<string>()
    for (const p of s.processes) {
      alive.add(p.name)
      const h = (this.hist[p.name] ??= { cpu: [], mem: [] })
      push(h.cpu, p.state === 'RUNNING' ? p.cpuPercent : 0)
      push(h.mem, p.state === 'RUNNING' ? p.rssKb : 0)
    }
    for (const k of Object.keys(this.hist)) if (!alive.has(k)) delete this.hist[k]
  }

  toast(kind: 'ok' | 'err', text: string) {
    const id = this.nextId++
    this.toasts.push({ id, kind, text })
    setTimeout(() => { this.toasts = this.toasts.filter((t) => t.id !== id) }, kind === 'err' ? 8000 : 3500)
  }

  /** Ejecuta una operación, notifica el resultado y refresca el estado. */
  async run(key: string, title: string, fn: () => Promise<string>): Promise<boolean> {
    this.busy[key] = true
    try {
      const out = (await fn()).trim()
      if (out.includes('\n') || out.length > 90) this.output = { title, text: out }
      else this.toast('ok', out || title)
      return true
    } catch (e) {
      this.toast('err', errMsg(e))
      return false
    } finally {
      delete this.busy[key]
      this.refresh().catch(() => {})
    }
  }

  act(name: string, action: Action) {
    const verb = { start: 'Iniciar', stop: 'Detener', restart: 'Reiniciar', clear: 'Limpiar logs' }[action]
    return this.run(name, `${verb} ${name}`, () => api.action(name, action))
  }
}

export const store = new Store()
