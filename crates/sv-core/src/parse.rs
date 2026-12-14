//! Parsers puros (sin E/S) → fáciles de probar.

use std::collections::HashMap;

// ───────────────────────── supervisorctl status ─────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawStatus {
    /// Nombre completo (`group:proc` o `proc`).
    pub name: String,
    pub state: String,
    pub detail: String,
    pub pid: Option<u32>,
    /// `0:01:02` (solo RUNNING).
    pub uptime: Option<String>,
}

const STATES: [&str; 8] = [
    "RUNNING", "STOPPED", "STARTING", "BACKOFF", "STOPPING", "EXITED", "FATAL", "UNKNOWN",
];

pub fn parse_status(out: &str) -> Vec<RawStatus> {
    out.lines()
        .filter_map(|line| {
            let line = line.trim_end();
            if line.trim().is_empty() {
                return None;
            }
            let mut it = line.split_whitespace();
            let name = it.next()?;
            let state = it.next()?;
            if !STATES.contains(&state) {
                return None;
            }
            // Todo lo que sigue al estado, respetando el texto original.
            let after_name = line.trim_start()[name.len()..].trim_start();
            let detail = after_name[state.len()..].trim().to_string();
            let pid = detail
                .strip_prefix("pid ")
                .and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|n| n.parse().ok());
            let uptime = detail
                .split_once("uptime ")
                .map(|(_, u)| u.trim().to_string());
            Some(RawStatus {
                name: name.to_string(),
                state: state.to_string(),
                detail,
                pid,
                uptime,
            })
        })
        .collect()
}

// ───────────────────────── ficheros .conf ─────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// `program`, `group`, `supervisord`, `eventlistener`…
    pub kind: String,
    /// Nombre tras los dos puntos (vacío si no hay).
    pub name: String,
    /// Línea (0-based) de la cabecera.
    pub start: usize,
    /// Primera línea tras la sección (exclusiva).
    pub end: usize,
}

fn header(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    let inner = t.strip_prefix('[')?.strip_suffix(']')?;
    Some(match inner.split_once(':') {
        Some((k, n)) => (k.trim().to_string(), n.trim().to_string()),
        None => (inner.trim().to_string(), String::new()),
    })
}

pub fn sections(text: &str) -> Vec<Section> {
    let lines: Vec<&str> = text.lines().collect();
    let heads: Vec<(usize, String, String)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| header(l).map(|(k, n)| (i, k, n)))
        .collect();
    heads
        .iter()
        .enumerate()
        .map(|(idx, (start, kind, name))| Section {
            kind: kind.clone(),
            name: name.clone(),
            start: *start,
            end: heads.get(idx + 1).map(|h| h.0).unwrap_or(lines.len()),
        })
        .collect()
}

pub fn program_names(text: &str) -> Vec<String> {
    sections(text)
        .into_iter()
        .filter(|s| s.kind == "program")
        .map(|s| s.name)
        .collect()
}

/// Texto de la sección `[program:name]` (cabecera incluida).
pub fn program_section(text: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    sections(text)
        .into_iter()
        .find(|s| s.kind == "program" && s.name == name)
        .map(|s| lines[s.start..s.end].join("\n").trim_end().to_string())
}

/// Elimina la sección `[program:name]`. Devuelve `None` si no existía.
pub fn remove_program(text: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let s = sections(text)
        .into_iter()
        .find(|s| s.kind == "program" && s.name == name)?;
    let mut out: Vec<&str> = lines[..s.start].to_vec();
    out.extend_from_slice(&lines[s.end..]);
    let mut r = out.join("\n");
    if !r.is_empty() {
        r.push('\n');
    }
    Some(r)
}

/// Renombra `[program:old]` → `[program:new]`. También actualiza referencias
/// literales en `[group:x] programs=` y `%(program_name)s` no se toca.
pub fn rename_program(text: &str, old: &str, new: &str) -> Option<String> {
    let secs = sections(text);
    let target = secs
        .iter()
        .find(|s| s.kind == "program" && s.name == old)?
        .start;
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    lines[target] = format!("[program:{new}]");
    for s in secs.iter().filter(|s| s.kind == "group") {
        for l in &mut lines[s.start + 1..s.end] {
            if let Some((k, v)) = l.split_once('=')
                && k.trim() == "programs"
            {
                let v2: Vec<String> = v
                    .split(',')
                    .map(|p| {
                        if p.trim() == old {
                            new.to_string()
                        } else {
                            p.trim().to_string()
                        }
                    })
                    .collect();
                *l = format!("{}={}", k.trim_end(), v2.join(","));
            }
        }
    }
    let mut r = lines.join("\n");
    r.push('\n');
    Some(r)
}

/// Pares clave/valor de una sección (sin comentarios; continuaciones indentadas unidas).
pub fn options(section: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in section.lines().skip(1) {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') {
            continue;
        }
        let continuation = line.starts_with(' ') || line.starts_with('\t');
        if continuation && let Some(last) = out.last_mut() {
            last.1.push(' ');
            last.1.push_str(t);
            continue;
        }
        if let Some((k, v)) = t.split_once('=').or_else(|| t.split_once(':')) {
            out.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

pub fn valid_program_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 128
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Validación previa a escribir un .conf (supervisord acepta algunos errores en `reread`).
pub fn validate_programs(text: &str, other_files_programs: &[String]) -> Result<(), String> {
    let names = program_names(text);
    if names.is_empty() {
        return Err("El fichero debe contener al menos un [program:x]".into());
    }
    let mut seen = std::collections::HashSet::new();
    for n in &names {
        if !valid_program_name(n) {
            return Err(format!("Nombre de programa no válido: «{n}»"));
        }
        if !seen.insert(n.clone()) {
            return Err(format!("Sección [program:{n}] duplicada"));
        }
        if other_files_programs.contains(n) {
            return Err(format!(
                "Ya existe otro fichero que define el programa «{n}»"
            ));
        }
        let sec = program_section(text, n).unwrap_or_default();
        let has_cmd = options(&sec)
            .iter()
            .any(|(k, v)| k == "command" && !v.trim().is_empty());
        if !has_cmd {
            return Err(format!("[program:{n}] necesita un «command» no vacío"));
        }
    }
    Ok(())
}

// ───────────────────────── /proc ─────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcStat {
    pub pid: u32,
    pub ppid: u32,
    /// utime + stime en ticks de reloj.
    pub ticks: u64,
    pub threads: u32,
    pub rss_pages: u64,
}

/// Parsea una línea de `/proc/<pid>/stat` (el `comm` puede contener espacios y paréntesis).
pub fn parse_proc_stat(line: &str) -> Option<ProcStat> {
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    let pid = line[..open].trim().parse().ok()?;
    let rest: Vec<&str> = line[close + 1..].split_whitespace().collect();
    // campo n del manual → índice n-3
    let get = |n: usize| rest.get(n - 3).and_then(|v| v.parse::<u64>().ok());
    let rss = rest.get(24 - 3).and_then(|v| v.parse::<i64>().ok())?.max(0) as u64;
    Some(ProcStat {
        pid,
        ppid: get(4)? as u32,
        ticks: get(14)? + get(15)?,
        threads: get(20)? as u32,
        rss_pages: rss,
    })
}

pub fn proc_table(stats: &[ProcStat]) -> HashMap<u32, ProcStat> {
    stats.iter().map(|s| (s.pid, *s)).collect()
}

/// Agrega el proceso `root` y todos sus descendientes.
/// Devuelve (ticks, rss_pages, hilos, nº de procesos hijos).
pub fn aggregate_tree(
    root: u32,
    children: &HashMap<u32, Vec<u32>>,
    table: &HashMap<u32, ProcStat>,
) -> Option<(u64, u64, u32, u32)> {
    let r = table.get(&root)?;
    let (mut ticks, mut rss, mut thr, mut n) = (r.ticks, r.rss_pages, r.threads, 0u32);
    let mut stack: Vec<u32> = children.get(&root).cloned().unwrap_or_default();
    let mut guard = 0;
    while let Some(p) = stack.pop() {
        guard += 1;
        if guard > 20_000 {
            break;
        }
        if let Some(s) = table.get(&p) {
            ticks += s.ticks;
            rss += s.rss_pages;
            thr += s.threads;
            n += 1;
            if let Some(c) = children.get(&p) {
                stack.extend(c);
            }
        }
    }
    Some((ticks, rss, thr, n))
}

pub fn children_map(stats: &[ProcStat]) -> HashMap<u32, Vec<u32>> {
    let mut m: HashMap<u32, Vec<u32>> = HashMap::new();
    for s in stats {
        m.entry(s.ppid).or_default().push(s.pid);
    }
    m
}

/// Secciones `##NAME` de la salida del script de monitorización.
pub fn split_marked(out: &str) -> HashMap<&str, String> {
    let mut m: HashMap<&str, String> = HashMap::new();
    let mut cur: Option<&str> = None;
    for line in out.lines() {
        if let Some(name) = line.strip_prefix("##") {
            cur = Some(name.trim());
            m.entry(name.trim()).or_default();
        } else if let Some(c) = cur {
            let e = m.get_mut(c).unwrap();
            e.push_str(line);
            e.push('\n');
        }
    }
    m
}

/// `/proc/stat` primera línea → (total, idle).
pub fn parse_cpu_line(l: &str) -> Option<(u64, u64)> {
    let v: Vec<u64> = l
        .split_whitespace()
        .skip(1)
        .filter_map(|x| x.parse().ok())
        .collect();
    if v.len() < 5 {
        return None;
    }
    let idle = v[3] + v.get(4).copied().unwrap_or(0);
    Some((v.iter().take(8).sum(), idle))
}

pub fn meminfo_kb(text: &str, key: &str) -> Option<u64> {
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
        .and_then(|v| v.split_whitespace().next()?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_lines() {
        let out = "\
web:web_00                       RUNNING   pid 1234, uptime 1 day, 2:03:04
queue                            STOPPED   Dec 12 07:01 PM
bad                              FATAL     Exited too quickly (process log may have details)
mailer                           BACKOFF   Exited too quickly
error: <class 'socket.error'>, [Errno 2] No such file or directory: file: x
";
        let v = parse_status(out);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].name, "web:web_00");
        assert_eq!(v[0].pid, Some(1234));
        assert_eq!(v[0].uptime.as_deref(), Some("1 day, 2:03:04"));
        assert_eq!(v[1].state, "STOPPED");
        assert_eq!(v[1].detail, "Dec 12 07:01 PM");
        assert_eq!(v[2].state, "FATAL");
    }

    const CONF: &str = "\
; comentario
[program:a]
command=/bin/a
autostart=true

[program:b]
command=/bin/b --x
environment=A=1,
  B=2

[group:g]
programs=a,b
";

    #[test]
    fn conf_sections() {
        assert_eq!(program_names(CONF), vec!["a", "b"]);
        let b = program_section(CONF, "b").unwrap();
        assert!(b.starts_with("[program:b]"));
        let o = options(&b);
        assert_eq!(o[0], ("command".into(), "/bin/b --x".into()));
        assert_eq!(o[1].1, "A=1, B=2");
    }

    #[test]
    fn conf_remove_rename() {
        let r = remove_program(CONF, "a").unwrap();
        assert_eq!(program_names(&r), vec!["b"]);
        assert!(r.contains("[group:g]"));
        let n = rename_program(CONF, "b", "worker-b").unwrap();
        assert_eq!(program_names(&n), vec!["a", "worker-b"]);
        assert!(n.contains("programs=a,worker-b"));
        assert!(rename_program(CONF, "zzz", "x").is_none());
    }

    #[test]
    fn proc_stat_with_weird_comm() {
        let l = "42 (my (weird) proc) S 1 42 42 0 -1 4194560 100 0 0 0 150 50 0 0 20 0 3 0 1000 1000000 777 18446744073709551615 0 0 0 0 0 0 0 0 0 0 0 0 17 0 0 0 0 0 0";
        let s = parse_proc_stat(l).unwrap();
        assert_eq!(
            (s.pid, s.ppid, s.ticks, s.threads, s.rss_pages),
            (42, 1, 200, 3, 777)
        );
    }

    #[test]
    fn tree_aggregate() {
        let st = vec![
            ProcStat {
                pid: 1,
                ppid: 0,
                ticks: 10,
                threads: 1,
                rss_pages: 5,
            },
            ProcStat {
                pid: 2,
                ppid: 1,
                ticks: 20,
                threads: 2,
                rss_pages: 6,
            },
            ProcStat {
                pid: 3,
                ppid: 2,
                ticks: 30,
                threads: 3,
                rss_pages: 7,
            },
            ProcStat {
                pid: 9,
                ppid: 0,
                ticks: 99,
                threads: 1,
                rss_pages: 1,
            },
        ];
        let t = proc_table(&st);
        let c = children_map(&st);
        assert_eq!(aggregate_tree(1, &c, &t), Some((60, 18, 6, 2)));
        assert_eq!(aggregate_tree(77, &c, &t), None);
    }

    #[test]
    fn validation() {
        assert!(validate_programs(CONF, &[]).is_ok());
        assert!(validate_programs("[program:x]\ncommand=\n", &[]).is_err());
        assert!(
            validate_programs("[program:x]\ncommand=a\n[program:x]\ncommand=b\n", &[]).is_err()
        );
        assert!(validate_programs("[program:x]\ncommand=a\n", &["x".into()]).is_err());
        assert!(validate_programs("[supervisord]\nnodaemon=true\n", &[]).is_err());
    }

    #[test]
    fn names() {
        assert!(valid_program_name("worker_1-a.b"));
        assert!(!valid_program_name("a b"));
        assert!(!valid_program_name("a/../b"));
        assert!(!valid_program_name(""));
    }
}
