//! Lógica de alto nivel sobre `supervisord` (vía `supervisorctl` + ficheros .conf).

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    parse::{self, RawStatus},
    ssh::{Session, sh_quote},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorConfig {
    /// Comando de `supervisorctl` (puedes añadir `-c /ruta/supervisord.conf`).
    pub ctl: String,
    /// Directorio con los `.conf` de los programas.
    pub conf_dir: String,
    /// Extensión de los ficheros (`.conf` en Debian, `.ini` en RHEL).
    pub ext: String,
    /// Nombre de la unidad systemd (`supervisor` / `supervisord`).
    pub service: String,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            ctl: "supervisorctl".into(),
            conf_dir: "/etc/supervisor/conf.d".into(),
            ext: ".conf".into(),
            service: "supervisor".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    pub config: SupervisorConfig,
    pub version: Option<String>,
    pub found_ctl: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub hostname: String,
    pub kernel: String,
    pub uptime_secs: u64,
    pub load: [f64; 3],
    pub cores: u32,
    pub cpu_percent: Option<f64>,
    pub mem_total_kb: u64,
    pub mem_available_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
    pub disk_total_kb: u64,
    pub disk_used_kb: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub name: String,
    pub group: String,
    pub state: String,
    pub pid: Option<u32>,
    pub uptime: Option<String>,
    pub detail: String,
    /// % de un núcleo (como `top`), incluye procesos hijos.
    pub cpu_percent: Option<f64>,
    pub rss_kb: Option<u64>,
    pub threads: Option<u32>,
    pub children: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub ts_ms: u64,
    pub server: ServerInfo,
    pub processes: Vec<ProcessInfo>,
    /// Si `supervisorctl status` no pudo hablar con supervisord.
    pub supervisor_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerConf {
    pub name: String,
    pub section: String,
    pub options: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFile {
    pub path: String,
    pub content: String,
    pub workers: Vec<WorkerConf>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Start,
    Stop,
    Restart,
    Clear,
}

impl Action {
    fn verb(self) -> &'static str {
        match self {
            Action::Start => "start",
            Action::Stop => "stop",
            Action::Restart => "restart",
            Action::Clear => "clear",
        }
    }
}

struct Prev {
    at: Instant,
    cpu: Option<(u64, u64)>,
    ticks: HashMap<u32, u64>,
}

pub struct Supervisor {
    sess: Session,
    cfg: Mutex<SupervisorConfig>,
    prev: Mutex<Option<Prev>>,
}

/// Referencia segura a un proceso/grupo para usar en la shell.
fn valid_ref(n: &str) -> bool {
    n == "all"
        || (!n.is_empty()
            && n.len() <= 200
            && n.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':' | '*')))
}

fn check_ref(n: &str) -> Result<()> {
    if valid_ref(n) {
        Ok(())
    } else {
        Err(Error::Other(format!("Nombre de proceso no válido: {n}")))
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Supervisor {
    pub fn new(sess: Session) -> Self {
        Self {
            sess,
            cfg: Mutex::new(SupervisorConfig::default()),
            prev: Mutex::new(None),
        }
    }

    pub fn session(&self) -> &Session {
        &self.sess
    }

    pub fn config(&self) -> SupervisorConfig {
        self.cfg.lock().unwrap().clone()
    }

    pub fn set_config(&self, c: SupervisorConfig) -> Result<()> {
        let safe = |s: &str| {
            !s.is_empty() && !s.contains(['\n', '\'', '"', '`', '$', '\\', ';', '&', '|', '<', '>'])
        };
        if !safe(&c.conf_dir) || !c.conf_dir.starts_with('/') || c.conf_dir.contains("..") {
            return Err(Error::Other("Directorio de configuración no válido".into()));
        }
        if !c.ext.starts_with('.') || !safe(&c.ext) || c.ext.contains('/') {
            return Err(Error::Other("Extensión no válida".into()));
        }
        if !c
            .service
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '@'))
            || c.service.is_empty()
        {
            return Err(Error::Other("Nombre de servicio no válido".into()));
        }
        if c.ctl.trim().is_empty() || c.ctl.contains(['\n', ';', '&', '|', '`', '$']) {
            return Err(Error::Other("Comando supervisorctl no válido".into()));
        }
        *self.cfg.lock().unwrap() = c;
        Ok(())
    }

    fn ctl(&self) -> String {
        self.cfg.lock().unwrap().ctl.clone()
    }

    // ───────────── detección ─────────────

    pub async fn detect(&self) -> Result<Detected> {
        let script = r#"
d=""; for x in /etc/supervisor/conf.d /etc/supervisord.d /etc/supervisor.d /usr/local/etc/supervisor.d; do [ -d "$x" ] && d="$x" && break; done
echo "CONF_DIR=$d"
case "$d" in /etc/supervisord.d) echo EXT=.ini;; /etc/supervisor.d) echo EXT=.ini;; *) echo EXT=.conf;; esac
for s in supervisor supervisord; do if systemctl cat "$s" >/dev/null 2>&1; then echo "SERVICE=$s"; break; fi; done
c=$(command -v supervisorctl); echo "CTL=$c"
[ -n "$c" ] && echo "VERSION=$(supervisorctl version 2>/dev/null | head -n1)"
"#;
        let out = self.sess.run(script).await?;
        let mut cfg = SupervisorConfig::default();
        let mut d = Detected::default();
        for l in out.stdout.lines() {
            let Some((k, v)) = l.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k {
                "CONF_DIR" if !v.is_empty() => cfg.conf_dir = v.into(),
                "EXT" => cfg.ext = v.into(),
                "SERVICE" if !v.is_empty() => cfg.service = v.into(),
                "CTL" => d.found_ctl = !v.is_empty(),
                "VERSION" if !v.is_empty() => d.version = Some(v.into()),
                _ => {}
            }
        }
        // Mantener el comando ctl que ya hubiese configurado el usuario.
        cfg.ctl = self.config().ctl;
        self.set_config(cfg.clone())?;
        d.config = cfg;
        Ok(d)
    }

    // ───────────── monitorización ─────────────

    pub async fn snapshot(&self) -> Result<Snapshot> {
        let script = format!(
            r#"
echo '##HOST'; hostname; uname -sr
echo '##UPTIME'; cat /proc/uptime
echo '##LOAD'; cat /proc/loadavg
echo '##MEM'; grep -E '^(MemTotal|MemAvailable|SwapTotal|SwapFree):' /proc/meminfo
echo '##CPU'; head -n1 /proc/stat; nproc
echo '##SYS'; getconf CLK_TCK; getconf PAGESIZE
echo '##DISK'; df -Pk / | tail -n1
echo '##STATUS'; {ctl} status 2>&1
echo '##PROCS'; cat /proc/[0-9]*/stat 2>/dev/null
exit 0
"#,
            ctl = self.ctl()
        );
        let out = self.sess.run(&script).await?;
        let at = Instant::now();
        let sec = parse::split_marked(&out.stdout);
        let get = |k: &str| sec.get(k).map(String::as_str).unwrap_or("");

        let mut host = get("HOST").lines();
        let hostname = host.next().unwrap_or("").to_string();
        let kernel = host.next().unwrap_or("").to_string();
        let uptime_secs = get("UPTIME")
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0) as u64;
        let l: Vec<f64> = get("LOAD")
            .split_whitespace()
            .take(3)
            .filter_map(|v| v.parse().ok())
            .collect();
        let load = [
            l.first().copied().unwrap_or(0.0),
            l.get(1).copied().unwrap_or(0.0),
            l.get(2).copied().unwrap_or(0.0),
        ];
        let mem = get("MEM");
        let mut cpu_lines = get("CPU").lines();
        let cpu_now = cpu_lines.next().and_then(parse::parse_cpu_line);
        let cores = cpu_lines
            .next()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(1);
        let mut sys = get("SYS").lines();
        let clk: f64 = sys
            .next()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(100.0);
        let page_kb: u64 = sys
            .next()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(4096)
            / 1024;
        let disk: Vec<&str> = get("DISK").split_whitespace().collect();
        let disk_total_kb = disk.get(1).and_then(|v| v.parse().ok()).unwrap_or(0);
        let disk_used_kb = disk.get(2).and_then(|v| v.parse().ok()).unwrap_or(0);

        let stats: Vec<_> = get("PROCS")
            .lines()
            .filter_map(parse::parse_proc_stat)
            .collect();
        let table = parse::proc_table(&stats);
        let children = parse::children_map(&stats);
        let raw: Vec<RawStatus> = parse::parse_status(get("STATUS"));
        let supervisor_error = if raw.is_empty() && !get("STATUS").trim().is_empty() {
            Some(get("STATUS").trim().to_string())
        } else {
            None
        };

        // CPU: delta contra la muestra anterior.
        let mut prev_guard = self.prev.lock().unwrap();
        let (dt, prev_cpu, prev_ticks) = match prev_guard.as_ref() {
            Some(p) => (at.duration_since(p.at).as_secs_f64(), p.cpu, Some(&p.ticks)),
            None => (0.0, None, None),
        };
        let cpu_percent = match (cpu_now, prev_cpu) {
            (Some((t, i)), Some((pt, pi))) if t > pt => Some(
                (1.0 - (i.saturating_sub(pi)) as f64 / (t - pt) as f64).clamp(0.0, 1.0) * 100.0,
            ),
            _ => None,
        };

        let mut new_ticks = HashMap::new();
        let processes = raw
            .into_iter()
            .map(|r| {
                let group = r
                    .name
                    .split_once(':')
                    .map(|(g, _)| g.to_string())
                    .unwrap_or_else(|| r.name.clone());
                let agg = r.pid.and_then(|pid| {
                    parse::aggregate_tree(pid, &children, &table).map(|a| (pid, a))
                });
                let (mut cpu, mut rss, mut thr, mut ch) = (None, None, None, None);
                if let Some((pid, (ticks, pages, threads, n))) = agg {
                    new_ticks.insert(pid, ticks);
                    if let (Some(pt), true) = (prev_ticks.and_then(|m| m.get(&pid)), dt > 0.0) {
                        cpu = Some(ticks.saturating_sub(*pt) as f64 / clk / dt * 100.0);
                    }
                    rss = Some(pages * page_kb);
                    thr = Some(threads);
                    ch = Some(n);
                }
                ProcessInfo {
                    name: r.name,
                    group,
                    state: r.state,
                    pid: r.pid,
                    uptime: r.uptime,
                    detail: r.detail,
                    cpu_percent: cpu,
                    rss_kb: rss,
                    threads: thr,
                    children: ch,
                }
            })
            .collect();
        *prev_guard = Some(Prev {
            at,
            cpu: cpu_now,
            ticks: new_ticks,
        });

        Ok(Snapshot {
            ts_ms: now_ms(),
            server: ServerInfo {
                hostname,
                kernel,
                uptime_secs,
                load,
                cores,
                cpu_percent,
                mem_total_kb: parse::meminfo_kb(mem, "MemTotal").unwrap_or(0),
                mem_available_kb: parse::meminfo_kb(mem, "MemAvailable").unwrap_or(0),
                swap_total_kb: parse::meminfo_kb(mem, "SwapTotal").unwrap_or(0),
                swap_free_kb: parse::meminfo_kb(mem, "SwapFree").unwrap_or(0),
                disk_total_kb,
                disk_used_kb,
            },
            processes,
            supervisor_error,
        })
    }

    // ───────────── acciones sobre procesos ─────────────

    pub async fn action(&self, name: &str, action: Action) -> Result<String> {
        check_ref(name)?;
        let out = self
            .sess
            .run(&format!(
                "{} {} {} 2>&1",
                self.ctl(),
                action.verb(),
                sh_quote(name)
            ))
            .await?;
        // supervisorctl devuelve 0 aunque algunos procesos fallen: hay que leer el texto.
        let text = out.combined();
        if text.contains("ERROR") || text.contains("error:") || !out.ok() {
            // "already started" / "not running" no son fallos reales
            let benign = text
                .lines()
                .filter(|l| l.contains("ERROR"))
                .all(|l| l.contains("already started") || l.contains("not running"));
            if !benign {
                return Err(Error::Command(text));
            }
        }
        Ok(text)
    }

    pub async fn tail(&self, name: &str, stderr: bool, bytes: u32) -> Result<String> {
        check_ref(name)?;
        let bytes = bytes.clamp(256, 400_000);
        let out = self
            .sess
            .run(&format!(
                "{} tail -{} {} {} 2>&1",
                self.ctl(),
                bytes,
                sh_quote(name),
                if stderr { "stderr" } else { "stdout" }
            ))
            .await?;
        Ok(out.stdout)
    }

    /// Log de supervisord (`supervisorctl maintail`).
    pub async fn main_log(&self, bytes: u32) -> Result<String> {
        let bytes = bytes.clamp(256, 400_000);
        Ok(self
            .sess
            .run(&format!("{} maintail -{} 2>&1", self.ctl(), bytes))
            .await?
            .stdout)
    }

    // ───────────── configuración ─────────────

    /// Lee TODOS los ficheros de configuración que supervisord carga: el principal
    /// (detectado desde el proceso en marcha o rutas habituales), los de `[include] files=`
    /// y, además, los del directorio configurado.
    pub async fn list_configs(&self) -> Result<Vec<ConfigFile>> {
        let c = self.config();
        let script = format!(
            r##"
emit() {{ [ -f "$1" ] && {{ echo "#@@SV-FILE@@ $1"; cat "$1"; echo; }}; }}
main=$(ps -eo args= 2>/dev/null | grep -E '^([^ ]*python[^ ]* )?[^ ]*supervisord( |$)' | grep -oE '(^| )(-c|--configuration)[= ][^ ]+' | head -n1 | sed -E 's/^ ?(-c|--configuration)[= ]//')
if [ -z "$main" ] || [ ! -f "$main" ]; then main=""; for m in /etc/supervisor/supervisord.conf /etc/supervisord.conf /usr/local/etc/supervisord.conf /etc/supervisor/supervisor.conf; do [ -f "$m" ] && main="$m" && break; done; fi
if [ -n "$main" ]; then
  emit "$main"
  d=$(dirname "$main")
  inc=$(awk '/^\[include\]/{{f=1;next}} /^\[/{{f=0}} f && /^[ 	]*files[ 	]*[=:]/{{sub(/^[^=:]*[=:]/,""); print}}' "$main")
  cd "$d" 2>/dev/null
  for pat in $inc; do for f in $pat; do case "$f" in /*) emit "$f";; *) emit "$d/$f";; esac; done; done
fi
for f in {dir}/*{ext}; do emit "$f"; done
exit 0
"##,
            dir = sh_quote(&c.conf_dir),
            ext = c.ext
        );
        let out = self.sess.run(&script).await?;
        let mut files: Vec<(String, String)> = Vec::new();
        let mut skipping = false;
        for line in out.stdout.lines() {
            if let Some(p) = line.strip_prefix("#@@SV-FILE@@ ") {
                let p = p.trim().to_string();
                skipping = files.iter().any(|(x, _)| *x == p);
                if !skipping {
                    files.push((p, String::new()));
                }
            } else if skipping {
                continue;
            } else if let Some(f) = files.last_mut() {
                f.1.push_str(line);
                f.1.push('\n');
            }
        }
        Ok(files
            .into_iter()
            .map(|(path, content)| {
                let workers = parse::program_names(&content)
                    .into_iter()
                    .filter_map(|n| {
                        let section = parse::program_section(&content, &n)?;
                        let options = parse::options(&section);
                        Some(WorkerConf {
                            name: n,
                            section,
                            options,
                        })
                    })
                    .collect();
                ConfigFile {
                    path,
                    content: content.trim_end().to_string() + "\n",
                    workers,
                }
            })
            .collect())
    }

    /// Caracteres seguros para interpolar la ruta en la shell.
    fn safe_path(path: &str) -> Result<()> {
        if path.starts_with('/')
            && !path.contains("..")
            && !path.contains([
                '\n', '\'', '"', '`', '$', '\\', ';', '&', '|', '<', '>', '*', '?',
            ])
        {
            Ok(())
        } else {
            Err(Error::Other("Ruta de configuración no permitida".into()))
        }
    }

    /// Un fichero existente solo se puede modificar si supervisord lo carga.
    async fn check_existing(&self, path: &str) -> Result<()> {
        Self::safe_path(path)?;
        if self.list_configs().await?.iter().any(|f| f.path == path) {
            Ok(())
        } else {
            Err(Error::Other(
                "Ese fichero no forma parte de la configuración de supervisord".into(),
            ))
        }
    }

    fn check_conf_path(&self, path: &str) -> Result<()> {
        let c = self.config();
        let ok = path.starts_with(&format!("{}/", c.conf_dir))
            && path.ends_with(&c.ext)
            && !path.contains("..")
            && !path.contains(['\n', '\'', '"', '`', '$', '\\'])
            && !path[c.conf_dir.len() + 1..].contains('/');
        if ok {
            Ok(())
        } else {
            Err(Error::Other("Ruta de configuración no permitida".into()))
        }
    }

    /// reread + update; si `reread` falla, restaura el estado anterior con `rollback`.
    async fn apply(&self, rollback: &str) -> Result<String> {
        let ctl = self.ctl();
        let re = self.sess.run(&format!("{ctl} reread 2>&1")).await?;
        let rt = re.combined();
        if !re.ok() || rt.contains("ERROR") || rt.contains("error:") {
            let _ = self.sess.run(rollback).await;
            return Err(Error::Command(format!(
                "supervisord rechazó la configuración:\n{rt}"
            )));
        }
        let up = self.sess.run(&format!("{ctl} update 2>&1")).await?;
        Ok(format!("{rt}\n{}", up.combined()).trim().to_string())
    }

    /// Guarda un fichero existente (o nuevo si `create`) y lo aplica.
    pub async fn save_config(&self, path: &str, content: &str, create: bool) -> Result<String> {
        if create {
            self.check_conf_path(path)?;
        } else {
            self.check_existing(path).await?;
        }
        let p = sh_quote(path);
        if create {
            let ex = self.sess.run(&format!("[ -e {p} ]")).await?;
            if ex.ok() {
                return Err(Error::Other("Ya existe un fichero con ese nombre".into()));
            }
        } else {
            self.sess.run_ok(&format!("cp -p {p} {p}.bak")).await?;
        }
        let others: Vec<String> = self
            .list_configs()
            .await?
            .into_iter()
            .filter(|f| f.path != path)
            .flat_map(|f| f.workers.into_iter().map(|w| w.name))
            .collect();
        parse::validate_programs(content, &others).map_err(Error::Other)?;
        self.sess.write_file(path, content).await?;
        let rollback = if create {
            format!("rm -f {p}")
        } else {
            format!("mv -f {p}.bak {p}")
        };
        self.apply(&rollback).await
    }

    /// Crea un worker nuevo en `<conf_dir>/<name><ext>`.
    pub async fn create_worker(&self, name: &str, section_body: &str) -> Result<String> {
        if !parse::valid_program_name(name) {
            return Err(Error::Other(
                "Nombre no válido (usa letras, números, _ - .)".into(),
            ));
        }
        if self.find_worker(name).await?.is_some() {
            return Err(Error::Other(format!(
                "Ya existe un worker llamado «{name}»"
            )));
        }
        let c = self.config();
        let path = format!("{}/{}{}", c.conf_dir, name, c.ext);
        let body = section_body.trim();
        let content = if body.starts_with('[') {
            format!("{body}\n")
        } else {
            format!("[program:{name}]\n{body}\n")
        };
        self.save_config(&path, &content, true).await
    }

    async fn find_worker(&self, name: &str) -> Result<Option<ConfigFile>> {
        Ok(self
            .list_configs()
            .await?
            .into_iter()
            .find(|f| f.workers.iter().any(|w| w.name == name)))
    }

    pub async fn delete_worker(&self, name: &str) -> Result<String> {
        if !parse::valid_program_name(name) {
            return Err(Error::Other("Nombre no válido".into()));
        }
        let file = self
            .find_worker(name)
            .await?
            .ok_or_else(|| Error::Other(format!("No se encontró la configuración de «{name}»")))?;
        Self::safe_path(&file.path)?;
        let ctl = self.ctl();
        let _ = self
            .sess
            .run(&format!("{ctl} stop {}:* 2>&1", sh_quote(name)))
            .await;
        let p = sh_quote(&file.path);
        let rest = parse::remove_program(&file.content, name).unwrap_or_default();
        if parse::program_names(&rest).is_empty() {
            // Se conserva una copia .bak recuperable.
            self.sess.run_ok(&format!("mv -f {p} {p}.bak")).await?;
        } else {
            self.sess.run_ok(&format!("cp -p {p} {p}.bak")).await?;
            self.sess.write_file(&file.path, &rest).await?;
        }
        self.apply(&format!("mv -f {p}.bak {p}")).await
    }

    pub async fn rename_worker(&self, old: &str, new: &str) -> Result<String> {
        if !parse::valid_program_name(old) || !parse::valid_program_name(new) {
            return Err(Error::Other(
                "Nombre no válido (usa letras, números, _ - .)".into(),
            ));
        }
        if old == new {
            return Err(Error::Other("El nombre nuevo es igual al actual".into()));
        }
        let files = self.list_configs().await?;
        if files
            .iter()
            .any(|f| f.workers.iter().any(|w| w.name == new))
        {
            return Err(Error::Other(format!("Ya existe un worker llamado «{new}»")));
        }
        let file = files
            .into_iter()
            .find(|f| f.workers.iter().any(|w| w.name == old))
            .ok_or_else(|| Error::Other(format!("No se encontró la configuración de «{old}»")))?;
        Self::safe_path(&file.path)?;
        let content = parse::rename_program(&file.content, old, new)
            .ok_or_else(|| Error::Other("Sección no encontrada".into()))?;

        // ¿Estaba en marcha? (para relanzarlo con el nombre nuevo)
        let ctl = self.ctl();
        let st = self
            .sess
            .run(&format!("{ctl} status {}:* 2>&1", sh_quote(old)))
            .await?;
        let was_running = parse::parse_status(&st.stdout)
            .iter()
            .any(|s| s.state == "RUNNING");
        let _ = self
            .sess
            .run(&format!("{ctl} stop {}:* 2>&1", sh_quote(old)))
            .await;

        // Si el fichero se llama igual que el worker, se renombra también.
        let c = self.config();
        let old_path = file.path.clone();
        let stem_match =
            old_path == format!("{}/{}{}", c.conf_dir, old, c.ext) && file.workers.len() == 1;
        let new_path = if stem_match {
            format!("{}/{}{}", c.conf_dir, new, c.ext)
        } else {
            old_path.clone()
        };
        if new_path != old_path {
            self.check_conf_path(&new_path)?;
        }
        let (po, pn) = (sh_quote(&old_path), sh_quote(&new_path));
        self.sess.run_ok(&format!("cp -p {po} {po}.bak")).await?;
        self.sess.write_file(&new_path, &content).await?;
        if new_path != old_path {
            self.sess.run_ok(&format!("rm -f {po}")).await?;
        }
        let rollback = if new_path != old_path {
            format!("rm -f {pn}; mv -f {po}.bak {po}")
        } else {
            format!("mv -f {po}.bak {po}")
        };
        let mut msg = self.apply(&rollback).await?;
        if was_running {
            let r = self
                .sess
                .run(&format!("{ctl} start {}:* 2>&1", sh_quote(new)))
                .await?;
            msg.push('\n');
            msg.push_str(&r.combined());
        }
        Ok(msg.trim().to_string())
    }

    // ───────────── servicio supervisor ─────────────

    /// `supervisorctl reload`: reinicia supervisord y todos sus programas.
    pub async fn reload(&self) -> Result<String> {
        let out = self
            .sess
            .run(&format!("{} reload 2>&1", self.ctl()))
            .await?;
        Ok(out.combined())
    }

    /// `systemctl restart <servicio>` (con fallback a `service`).
    pub async fn restart_service(&self) -> Result<String> {
        let s = self.config().service;
        let out = self
            .sess
            .run(&format!(
                "systemctl restart {s} 2>&1 || service {s} restart 2>&1"
            ))
            .await?;
        if out.ok() {
            Ok(format!("Servicio «{s}» reiniciado. {}", out.combined())
                .trim()
                .to_string())
        } else {
            Err(Error::Command(out.combined()))
        }
    }
}
