/** Sustituye la sección [program:name] dentro de un fichero .conf. */
export function replaceSection(content: string, name: string, section: string): string {
  const lines = content.split('\n')
  const isHead = (l: string) => /^\s*\[.*\]\s*$/.test(l)
  const start = lines.findIndex((l) => l.trim() === `[program:${name}]`)
  if (start < 0) return content
  let end = lines.findIndex((l, i) => i > start && isHead(l))
  if (end < 0) end = lines.length
  const repl = section.trimEnd().split('\n')
  if (end < lines.length) repl.push('')
  return [...lines.slice(0, start), ...repl, ...lines.slice(end)].join('\n').replace(/\n*$/, '\n')
}

export const PRESET_KEYS = [
  'command', 'directory', 'user', 'numprocs', 'autostart', 'autorestart',
  'startsecs', 'startretries', 'stopsignal', 'stopwaitsecs', 'stdout_logfile', 'stderr_logfile',
  'redirect_stderr', 'environment',
]

export interface WorkerForm {
  name: string; command: string; directory: string; user: string; numprocs: number
  autostart: boolean; autorestart: string; stdout: string; stderr: string
  environment: string; extra: string
}

export const emptyForm = (): WorkerForm => ({
  name: '', command: '', directory: '', user: '', numprocs: 1, autostart: true,
  autorestart: 'true', stdout: '', stderr: '', environment: '', extra: '',
})

export function formToBody(f: WorkerForm): string {
  const L: string[] = [`command=${f.command.trim()}`]
  const add = (k: string, v: string) => v.trim() && L.push(`${k}=${v.trim()}`)
  add('directory', f.directory)
  add('user', f.user)
  if (f.numprocs > 1) {
    L.push(`numprocs=${f.numprocs}`, 'process_name=%(program_name)s_%(process_num)02d')
  }
  L.push(`autostart=${f.autostart}`, `autorestart=${f.autorestart}`)
  add('stdout_logfile', f.stdout || `/var/log/supervisor/${f.name}.out.log`)
  add('stderr_logfile', f.stderr || `/var/log/supervisor/${f.name}.err.log`)
  add('environment', f.environment)
  if (f.extra.trim()) L.push(...f.extra.trim().split('\n'))
  return L.join('\n')
}
