//! Cliente SSH mínimo basado en `russh`: una conexión persistente sobre la que
//! se abren canales `exec` cortos. Sin PTY, sin shell interactiva → muy ligero.

use std::{path::PathBuf, sync::Arc, time::Duration};

use russh::{
    ChannelMsg,
    client::{self, Handle},
    keys::{
        HashAlg, PrivateKeyWithHashAlg, PublicKey, agent::AgentIdentity, known_hosts,
        load_secret_key,
    },
};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use zeroize::{Zeroize, Zeroizing};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AuthMethod {
    /// ssh-agent (o Pageant / agente de OpenSSH en Windows) y, si no basta,
    /// las `IdentityFile` de `~/.ssh/config` y las claves por defecto sin passphrase.
    Agent,
    Password {
        password: String,
    },
    KeyFile {
        path: String,
        passphrase: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SudoMode {
    /// Se ejecuta tal cual (usuario root o con permisos sobre el socket de supervisor).
    None,
    /// `sudo -n` (NOPASSWD).
    NoPassword,
    /// `sudo -S` con contraseña (la de sudo, o la de login SSH si no se indica otra).
    #[serde(alias = "same_password")]
    Password,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectParams {
    /// Host, IP o alias definido en `~/.ssh/config`.
    pub host: String,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub auth: AuthMethod,
    #[serde(default = "default_sudo")]
    pub sudo: SudoMode,
    /// Contraseña de sudo (solo en memoria; nunca se guarda).
    #[serde(default)]
    pub sudo_password: Option<String>,
    /// Aceptar y recordar la clave del servidor si es la primera vez (TOFU).
    #[serde(default)]
    pub accept_new_host: bool,
}

impl ConnectParams {
    /// Sobrescribe con ceros todas las credenciales (contraseña, passphrase y
    /// contraseña de sudo). Se llama en cuanto termina el intento de conexión.
    pub fn scrub(&mut self) {
        match &mut self.auth {
            AuthMethod::Password { password } => password.zeroize(),
            AuthMethod::KeyFile { passphrase, .. } => {
                if let Some(p) = passphrase {
                    p.zeroize();
                }
            }
            AuthMethod::Agent => {}
        }
        if let Some(p) = &mut self.sudo_password {
            p.zeroize();
        }
    }
}

fn default_sudo() -> SudoMode {
    SudoMode::None
}

#[derive(Debug, Clone, Default)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<u32>,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
    /// Stdout + stderr combinados, para mostrar al usuario.
    pub fn combined(&self) -> String {
        let mut s = self.stdout.trim_end().to_string();
        let e = self.stderr.trim();
        if !e.is_empty() {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str(e);
        }
        s
    }
}

struct Client {
    host: String,
    port: u16,
    accept_new: bool,
}

impl client::Handler for Client {
    type Error = Error;

    async fn check_server_key(
        &mut self,
        key: &russh::keys::PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Error> {
        let pk: PublicKey = match key {
            russh::keys::PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
            russh::keys::PublicKeyOrCertificate::Certificate(c) => {
                PublicKey::from(c.public_key().clone())
            }
        };
        match known_hosts::check_known_hosts(&self.host, self.port, &pk) {
            Ok(true) => Ok(true),
            Ok(false) => {
                if self.accept_new {
                    if let Some(home) = dirs::home_dir() {
                        let _ = std::fs::create_dir_all(home.join(".ssh"));
                    }
                    known_hosts::learn_known_hosts(&self.host, self.port, &pk)?;
                    Ok(true)
                } else {
                    Err(Error::UnknownHostKey {
                        host: self.host.clone(),
                        algorithm: pk.algorithm().to_string(),
                        fingerprint: pk.fingerprint(HashAlg::Sha256).to_string(),
                    })
                }
            }
            Err(russh::keys::Error::KeyChanged { line }) => Err(Error::HostKeyChanged {
                host: self.host.clone(),
                line,
            }),
            Err(e) => Err(e.into()),
        }
    }
}

pub struct Session {
    handle: Handle<Client>,
    sudo: SudoMode,
    sudo_password: Option<Zeroizing<String>>,
    pub label: String,
}

/// Datos resueltos tras aplicar `~/.ssh/config`.
struct Resolved {
    hostname: String,
    port: u16,
    user: String,
    identity_files: Vec<PathBuf>,
}

fn resolve(p: &ConnectParams) -> Resolved {
    let cfg =
        ssh2_config::SshConfig::parse_default_file(ssh2_config::ParseRule::ALLOW_UNKNOWN_FIELDS)
            .ok();
    let q = cfg.as_ref().map(|c| c.query(&p.host));
    let hostname = q
        .as_ref()
        .and_then(|q| q.host_name.clone())
        .unwrap_or_else(|| p.host.clone());
    let port = p
        .port
        .or_else(|| q.as_ref().and_then(|q| q.port))
        .unwrap_or(22);
    let user = p
        .user
        .clone()
        .filter(|u| !u.is_empty())
        .or_else(|| q.as_ref().and_then(|q| q.user.clone()))
        .or_else(|| {
            std::env::var("USER")
                .ok()
                .or_else(|| std::env::var("USERNAME").ok())
        })
        .unwrap_or_else(|| "root".into());
    let mut identity_files: Vec<PathBuf> = q
        .as_ref()
        .and_then(|q| q.identity_file.clone())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        for n in ["id_ed25519", "id_ecdsa", "id_rsa"] {
            let f = home.join(".ssh").join(n);
            if !identity_files.contains(&f) {
                identity_files.push(f);
            }
        }
    }
    Resolved {
        hostname,
        port,
        user,
        identity_files,
    }
}

/// Alias (`Host xxx`) definidos en `~/.ssh/config`, sin comodines.
pub fn list_ssh_config_hosts() -> Vec<String> {
    let Some(path) = dirs::home_dir().map(|h| h.join(".ssh").join("config")) else {
        return vec![];
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return vec![];
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        let Some(rest) = l
            .strip_prefix("Host ")
            .or_else(|| l.strip_prefix("host "))
            .or_else(|| l.strip_prefix("Host\t"))
        else {
            continue;
        };
        for h in rest.split_whitespace() {
            if !h.contains(['*', '?', '!']) && !out.iter().any(|x| x == h) {
                out.push(h.to_string());
            }
        }
    }
    out
}

/// Expande `~` / `~/` al directorio personal (válido también en Windows).
fn expand_tilde(p: &str) -> PathBuf {
    let p = p.trim();
    if p == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from(p));
    }
    if let Some(rest) = p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\"))
        && let Some(h) = dirs::home_dir()
    {
        return h.join(rest);
    }
    PathBuf::from(p)
}

pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

impl Session {
    pub async fn connect(p: &ConnectParams) -> Result<Session> {
        let r = resolve(p);
        let config = Arc::new(client::Config {
            keepalive_interval: Some(Duration::from_secs(20)),
            keepalive_max: 3,
            inactivity_timeout: None,
            ..Default::default()
        });
        let handler = Client {
            host: r.hostname.clone(),
            port: r.port,
            accept_new: p.accept_new_host,
        };
        let addr = (r.hostname.as_str(), r.port);
        let mut handle = tokio::time::timeout(
            Duration::from_secs(15),
            client::connect(config, addr, handler),
        )
        .await
        .map_err(|_| Error::Timeout)??;

        let ok = match &p.auth {
            AuthMethod::Password { password } => handle
                .authenticate_password(r.user.clone(), password.clone())
                .await?
                .success(),
            AuthMethod::KeyFile { path, passphrase } => {
                let key = load_secret_key(
                    expand_tilde(path),
                    passphrase.as_deref().filter(|p| !p.is_empty()),
                )?;
                auth_with_key(&mut handle, &r.user, key).await?
            }
            AuthMethod::Agent => {
                let mut ok = auth_with_any_agent(&mut handle, &r.user).await;
                if !ok {
                    for f in &r.identity_files {
                        if !f.exists() {
                            continue;
                        }
                        // Claves cifradas se omiten (sin passphrase no se pueden usar).
                        if let Ok(key) = load_secret_key(f, None)
                            && auth_with_key(&mut handle, &r.user, key).await?
                        {
                            ok = true;
                            break;
                        }
                    }
                }
                ok
            }
        };
        if !ok {
            return Err(Error::AuthFailed);
        }
        let session = Session {
            handle,
            sudo: p.sudo,
            sudo_password: if p.sudo == SudoMode::Password {
                p.sudo_password
                    .as_deref()
                    .filter(|x| !x.is_empty())
                    .map(|x| Zeroizing::new(x.to_string()))
                    .or(match &p.auth {
                        AuthMethod::Password { password } => Some(Zeroizing::new(password.clone())),
                        _ => None,
                    })
            } else {
                None
            },
            label: format!("{}@{}", r.user, r.hostname),
        };
        // Verifica sudo una sola vez al conectar: así una contraseña errónea se
        // detecta aquí y no se reintenta en cada refresco (evita bloqueos de cuenta).
        if session.sudo != SudoMode::None {
            let o = session.run("true").await?;
            if !o.ok() {
                return Err(Error::Command(format!(
                    "No se pudo usar sudo: {}",
                    o.combined()
                )));
            }
        }
        Ok(session)
    }

    pub fn is_closed(&self) -> bool {
        self.handle.is_closed()
    }

    pub async fn disconnect(&self) {
        let _ = self
            .handle
            .disconnect(russh::Disconnect::ByApplication, "bye", "en")
            .await;
    }

    /// Ejecuta un comando tal cual (sin sudo).
    pub async fn exec(&self, cmd: &str, stdin: Option<Vec<u8>>) -> Result<Output> {
        self.exec_timeout(cmd, stdin, Duration::from_secs(30)).await
    }

    async fn exec_timeout(&self, cmd: &str, stdin: Option<Vec<u8>>, t: Duration) -> Result<Output> {
        tokio::time::timeout(t, self.exec_inner(cmd, stdin))
            .await
            .map_err(|_| Error::Timeout)?
    }

    async fn exec_inner(&self, cmd: &str, stdin: Option<Vec<u8>>) -> Result<Output> {
        const MAX: usize = 16 * 1024 * 1024;
        let mut ch = self.handle.channel_open_session().await?;
        ch.exec(true, cmd.as_bytes().to_vec()).await?;
        if let Some(mut s) = stdin {
            let sent = ch.data(&s[..]).await;
            s.zeroize(); // puede contener la contraseña de sudo
            sent?;
        }
        ch.eof().await?;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut code = None;
        while let Some(msg) = ch.wait().await {
            match msg {
                ChannelMsg::Data { data } if out.len() < MAX => out.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, .. } if err.len() < MAX => {
                    err.extend_from_slice(&data)
                }
                ChannelMsg::ExitStatus { exit_status } => code = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        Ok(Output {
            stdout: String::from_utf8_lossy(&out).into_owned(),
            stderr: String::from_utf8_lossy(&err).into_owned(),
            code,
        })
    }

    /// Ejecuta un script de shell con los privilegios configurados (sudo).
    pub async fn run(&self, script: &str) -> Result<Output> {
        let script =
            format!("export LC_ALL=C PATH=\"$PATH:/usr/local/bin:/usr/sbin:/sbin\"; {script}");
        let q = sh_quote(&script);
        let (cmd, stdin) = match self.sudo {
            SudoMode::None => (format!("sh -c {q}"), None),
            SudoMode::NoPassword => (format!("sudo -n sh -c {q}"), None),
            SudoMode::Password => (
                format!("sudo -S -p '' sh -c {q}"),
                self.sudo_password
                    .as_ref()
                    .map(|p| format!("{}\n", p.as_str()).into_bytes()),
            ),
        };
        let out = self.exec(&cmd, stdin).await?;
        if self.sudo != SudoMode::None
            && (out.stderr.contains("a password is required")
                || out.stderr.contains("incorrect password")
                || out.stderr.contains("Sorry, try again"))
        {
            return Err(Error::Command(
                "sudo rechazó la contraseña (o requiere una). Revisa «Contraseña de sudo».".into(),
            ));
        }
        Ok(out)
    }

    /// Como `run`, pero convierte un código de salida ≠ 0 en error.
    pub async fn run_ok(&self, script: &str) -> Result<String> {
        let out = self.run(script).await?;
        if out.ok() {
            Ok(out.stdout)
        } else {
            Err(Error::Command(out.combined()))
        }
    }

    /// Escribe un fichero de forma atómica (tmp + mv). El contenido viaja en base64
    /// dentro del comando, de modo que stdin queda libre para la contraseña de sudo.
    pub async fn write_file(&self, path: &str, content: &str) -> Result<()> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        if content.len() > 256 * 1024 {
            return Err(Error::Other("Fichero demasiado grande (>256 KiB)".into()));
        }
        let b64 = STANDARD.encode(content.as_bytes());
        let p = sh_quote(path);
        let script = format!(
            "umask 022; t={p}.tmp.$$; echo '{b64}' | base64 -d > \"$t\" && {{ if [ -e {p} ]; then chmod --reference={p} \"$t\" 2>/dev/null; chown --reference={p} \"$t\" 2>/dev/null; fi; mv \"$t\" {p}; }}"
        );
        self.run_ok(&script).await.map(|_| ())
    }
}

async fn auth_with_key(
    handle: &mut Handle<Client>,
    user: &str,
    key: russh::keys::PrivateKey,
) -> Result<bool> {
    let hash = handle.best_supported_rsa_hash().await?.flatten();
    let res = handle
        .authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
        .await?;
    Ok(res.success())
}

async fn auth_with_any_agent(handle: &mut Handle<Client>, user: &str) -> bool {
    #[cfg(unix)]
    {
        if let Ok(a) = russh::keys::agent::client::AgentClient::connect_env().await
            && auth_with_agent(handle, user, a).await
        {
            return true;
        }
    }
    #[cfg(windows)]
    {
        if let Ok(a) = russh::keys::agent::client::AgentClient::connect_named_pipe(
            r"\\.\pipe\openssh-ssh-agent",
        )
        .await
        {
            if auth_with_agent(handle, user, a).await {
                return true;
            }
        }
        if let Ok(a) = russh::keys::agent::client::AgentClient::connect_pageant().await {
            if auth_with_agent(handle, user, a.dynamic()).await {
                return true;
            }
        }
    }
    let _ = (handle, user);
    false
}

async fn auth_with_agent<S>(
    handle: &mut Handle<Client>,
    user: &str,
    mut agent: russh::keys::agent::client::AgentClient<S>,
) -> bool
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Ok(ids) = agent.request_identities().await else {
        return false;
    };
    let rsa_hash = handle
        .best_supported_rsa_hash()
        .await
        .ok()
        .flatten()
        .flatten();
    for id in ids {
        let AgentIdentity::PublicKey { key, .. } = id else {
            continue;
        };
        let hash = if key.algorithm().is_rsa() {
            rsa_hash
        } else {
            None
        };
        if let Ok(res) = handle
            .authenticate_publickey_with(user, key, hash, &mut agent)
            .await
            && res.success()
        {
            return true;
        }
    }
    false
}
