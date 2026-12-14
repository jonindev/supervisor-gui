import { invoke as tauriInvoke } from '@tauri-apps/api/core'

/** Fuera de la ventana de Tauri (p. ej. en un navegador) no existe el puente con Rust. */
function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) {
    return Promise.reject({
      kind: 'other',
      message:
        'Estás viendo la interfaz en un navegador. Cierra esta pestaña y usa la ventana de la aplicación: ejecuta «pnpm tauri dev» (no «pnpm dev»).',
    })
  }
  return tauriInvoke<T>(cmd, args)
}

export type AuthMethod =
  | { type: 'agent' }
  | { type: 'password'; password: string }
  | { type: 'key_file'; path: string; passphrase?: string }
export type SudoMode = 'none' | 'no_password' | 'password'

export interface ConnectParams {
  host: string
  port?: number
  user?: string
  auth: AuthMethod
  sudo: SudoMode
  sudo_password?: string
  accept_new_host?: boolean
}

export interface SvError {
  kind: string
  message: string
  fingerprint?: string
  algorithm?: string
}

export interface SupervisorConfig { ctl: string; confDir: string; ext: string; service: string }
export interface ConnectInfo {
  label: string
  detected: { config: SupervisorConfig; version?: string; foundCtl: boolean }
}

export interface ServerInfo {
  hostname: string; kernel: string; uptimeSecs: number; load: [number, number, number]
  cores: number; cpuPercent: number | null
  memTotalKb: number; memAvailableKb: number; swapTotalKb: number; swapFreeKb: number
  diskTotalKb: number; diskUsedKb: number
}
export interface ProcessInfo {
  name: string; group: string; state: string; pid: number | null; uptime: string | null; detail: string
  cpuPercent: number | null; rssKb: number | null; threads: number | null; children: number | null
}
export interface Snapshot { tsMs: number; server: ServerInfo; processes: ProcessInfo[]; supervisorError: string | null }
export interface WorkerConf { name: string; section: string; options: [string, string][] }
export interface ConfigFile { path: string; content: string; workers: WorkerConf[] }
export type Action = 'start' | 'stop' | 'restart' | 'clear'

export interface Profile {
  name: string; host: string; port?: number; user?: string
  authType: 'agent' | 'password' | 'key_file'; keyPath?: string; sudo: SudoMode
}

export const api = {
  sshHosts: () => invoke<string[]>('ssh_hosts'),
  connect: (params: ConnectParams) => invoke<ConnectInfo>('connect', { params }),
  disconnect: () => invoke<void>('disconnect'),
  getConfig: () => invoke<SupervisorConfig>('get_config'),
  setConfig: (config: SupervisorConfig) => invoke<void>('set_config', { config }),
  snapshot: () => invoke<Snapshot>('snapshot'),
  action: (name: string, action: Action) => invoke<string>('process_action', { name, action }),
  tail: (name: string, stderr: boolean, bytes: number) => invoke<string>('tail', { name, stderr, bytes }),
  mainLog: (bytes: number) => invoke<string>('main_log', { bytes }),
  listConfigs: () => invoke<ConfigFile[]>('list_configs'),
  saveConfig: (path: string, content: string, create = false) =>
    invoke<string>('save_config', { path, content, create }),
  createWorker: (name: string, body: string) => invoke<string>('create_worker', { name, body }),
  deleteWorker: (name: string) => invoke<string>('delete_worker', { name }),
  renameWorker: (old: string, nuevo: string) => invoke<string>('rename_worker', { old, new: nuevo }),
  reload: () => invoke<string>('reload_supervisor'),
  restartService: () => invoke<string>('restart_service'),
  loadProfiles: () => invoke<Profile[]>('load_profiles'),
  saveProfiles: (profiles: Profile[]) => invoke<void>('save_profiles', { profiles }),
}

export function errMsg(e: unknown): string {
  if (e && typeof e === 'object' && 'message' in e) return String((e as SvError).message)
  return String(e)
}
