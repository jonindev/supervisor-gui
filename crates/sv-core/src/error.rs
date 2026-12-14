use serde::{Serialize, Serializer, ser::SerializeStruct};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Error SSH: {0}")]
    Ssh(#[from] russh::Error),
    #[error("Error de clave: {0}")]
    Key(#[from] russh::keys::Error),
    #[error("Error de E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("Autenticación rechazada por el servidor")]
    AuthFailed,
    #[error("El servidor {host} no está en known_hosts (huella {fingerprint})")]
    UnknownHostKey {
        host: String,
        algorithm: String,
        fingerprint: String,
    },
    #[error(
        "¡LA CLAVE DEL SERVIDOR {host} HA CAMBIADO! (línea {line} de known_hosts). Posible ataque MITM."
    )]
    HostKeyChanged { host: String, line: usize },
    #[error("Tiempo de espera agotado")]
    Timeout,
    #[error("No hay conexión activa")]
    NotConnected,
    #[error("{0}")]
    Command(String),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Ssh(_) => "ssh",
            Error::Key(_) => "key",
            Error::Io(_) => "io",
            Error::AuthFailed => "auth_failed",
            Error::UnknownHostKey { .. } => "unknown_host_key",
            Error::HostKeyChanged { .. } => "host_key_changed",
            Error::Timeout => "timeout",
            Error::NotConnected => "not_connected",
            Error::Command(_) => "command",
            Error::Other(_) => "other",
        }
    }
}

/// Serialización pensada para el frontend: `{ kind, message, fingerprint?, algorithm? }`.
impl Serialize for Error {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut st = s.serialize_struct("Error", 4)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        match self {
            Error::UnknownHostKey {
                fingerprint,
                algorithm,
                ..
            } => {
                st.serialize_field("fingerprint", fingerprint)?;
                st.serialize_field("algorithm", algorithm)?;
            }
            _ => {
                st.skip_field("fingerprint")?;
                st.skip_field("algorithm")?;
            }
        }
        st.end()
    }
}

pub type Result<T> = std::result::Result<T, Error>;
