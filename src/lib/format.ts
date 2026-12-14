export function kb(v: number | null | undefined): string {
  if (v == null) return '—'
  const u = ['KB', 'MB', 'GB', 'TB']
  let i = 0, n = v
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++ }
  return `${n >= 100 || i === 0 ? n.toFixed(0) : n.toFixed(1)} ${u[i]}`
}
export function pct(v: number | null | undefined, d = 1): string {
  return v == null ? '—' : `${v.toFixed(d)}%`
}
export function dur(secs: number): string {
  const d = Math.floor(secs / 86400), h = Math.floor((secs % 86400) / 3600), m = Math.floor((secs % 3600) / 60)
  return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m`
}
export const STATE_LABEL: Record<string, string> = {
  RUNNING: 'En marcha', STOPPED: 'Detenido', STARTING: 'Iniciando', BACKOFF: 'Reintentando',
  STOPPING: 'Deteniendo', EXITED: 'Terminó', FATAL: 'Fallo', UNKNOWN: 'Desconocido',
}
export const stateTone = (s: string): 'ok' | 'warn' | 'bad' | 'idle' =>
  s === 'RUNNING' ? 'ok' : ['STARTING', 'STOPPING', 'BACKOFF'].includes(s) ? 'warn' : ['FATAL', 'UNKNOWN'].includes(s) ? 'bad' : 'idle'
