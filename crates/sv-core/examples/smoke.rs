//! Prueba de humo contra un servidor real:
//! SV_HOST=127.0.0.1 SV_PORT=2222 SV_USER=tester SV_PASS=... cargo run --example smoke
use sv_core::*;

#[tokio::main]
async fn main() {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let mut p = ConnectParams {
        host: env("SV_HOST"),
        port: env("SV_PORT").parse().ok(),
        user: Some(env("SV_USER")),
        auth: AuthMethod::Password {
            password: env("SV_PASS"),
        },
        sudo: SudoMode::Password,
        sudo_password: None,
        accept_new_host: false,
    };
    match Session::connect(&p).await {
        Err(e) => {
            println!("1) sin aceptar host: {} -> {}", e.kind(), e);
            assert_eq!(e.kind(), "unknown_host_key");
        }
        Ok(_) => panic!("debería pedir confirmación de host"),
    }
    p.accept_new_host = true;
    let sess = Session::connect(&p).await.expect("connect");
    println!("2) conectado como {}", sess.label);
    let sup = Supervisor::new(sess);
    let d = sup.detect().await.unwrap();
    println!("3) detect: {:?}", d);

    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    sup.snapshot().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let s = sup.snapshot().await.unwrap();
    println!("4) snapshot: {}", serde_json::to_string_pretty(&s).unwrap());

    println!(
        "5) tail: {:?}",
        sup.tail("demo", false, 200).await.unwrap().lines().last()
    );
    println!(
        "6) restart: {}",
        sup.action("demo", Action::Restart).await.unwrap()
    );

    let body =
        "command=/bin/sh -c 'while true; do sleep 5; done'\nautostart=true\nautorestart=true\n";
    println!(
        "7) create: {}",
        sup.create_worker("sleeper", body).await.unwrap()
    );
    println!(
        "8) rename: {}",
        sup.rename_worker("sleeper", "napper").await.unwrap()
    );
    let st = sup.snapshot().await.unwrap();
    println!(
        "   estados: {:?}",
        st.processes
            .iter()
            .map(|p| (&p.name, &p.state))
            .collect::<Vec<_>>()
    );
    // config inválida → debe hacer rollback
    let bad = sup
        .save_config(
            "/etc/supervisor/conf.d/napper.conf",
            "[program:napper]\ncommand=\n[program:napper]\n",
            false,
        )
        .await;
    println!(
        "9) config inválida: {:?}",
        bad.as_ref().err().map(|e| e.to_string())
    );
    println!("10) delete: {}", sup.delete_worker("napper").await.unwrap());
    let st = sup.snapshot().await.unwrap();
    println!(
        "   estados: {:?}",
        st.processes
            .iter()
            .map(|p| (&p.name, &p.state))
            .collect::<Vec<_>>()
    );
    println!(
        "11) maintail: {}",
        sup.main_log(300)
            .await
            .unwrap()
            .lines()
            .last()
            .unwrap_or("")
    );
    sup.session().disconnect().await;
}
