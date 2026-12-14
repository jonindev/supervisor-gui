//! Comprueba los modos de sudo: SV_HOST SV_PORT SV_USER SV_PASS (login) y SV_SUDO (contraseña sudo).
use sv_core::*;

#[tokio::main]
async fn main() {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let mk = |sudo: SudoMode, pw: Option<&str>| ConnectParams {
        host: env("SV_HOST"),
        port: env("SV_PORT").parse().ok(),
        user: Some(env("SV_USER")),
        auth: AuthMethod::Password {
            password: env("SV_PASS"),
        },
        sudo,
        sudo_password: pw.map(str::to_string),
        accept_new_host: true,
    };
    for (label, p) in [
        (
            "sudo + contraseña correcta",
            mk(SudoMode::Password, Some(&env("SV_SUDO"))),
        ),
        (
            "sudo + contraseña incorrecta",
            mk(SudoMode::Password, Some("mala")),
        ),
        (
            "sudo sin contraseña (-n) pero el servidor la exige",
            mk(SudoMode::NoPassword, None),
        ),
        ("sin sudo", mk(SudoMode::None, None)),
    ] {
        match Session::connect(&p).await {
            Ok(s) => {
                let sup = Supervisor::new(s);
                let st = sup.snapshot().await.map(|x| x.supervisor_error);
                println!(
                    "{label}: CONECTA · snapshot supervisor_error={:?}",
                    st.map_err(|e| e.to_string())
                );
            }
            Err(e) => println!("{label}: ERROR -> {e}"),
        }
    }
}
