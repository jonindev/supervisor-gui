use sv_core::*;
#[tokio::main]
async fn main() {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let p = ConnectParams {
        host: env("SV_HOST"),
        port: env("SV_PORT").parse().ok(),
        user: Some(env("SV_USER")),
        auth: AuthMethod::Password {
            password: env("SV_PASS"),
        },
        sudo: SudoMode::Password,
        sudo_password: None,
        accept_new_host: true,
    };
    let sup = Supervisor::new(Session::connect(&p).await.unwrap());
    for f in sup.list_configs().await.unwrap() {
        println!(
            "{} -> {:?}",
            f.path,
            f.workers.iter().map(|w| &w.name).collect::<Vec<_>>()
        );
    }
    // editar un fichero fuera de conf.d (.ini en /opt/extra) y renombrar allí
    let cfgs = sup.list_configs().await.unwrap();
    let f = cfgs
        .iter()
        .find(|f| f.path.ends_with("cobros.ini"))
        .unwrap();
    let new = f.content.replace("sleep 1000", "sleep 2000");
    println!(
        "editar .ini: {}",
        sup.save_config(&f.path, &new, false)
            .await
            .unwrap()
            .replace('\n', " | ")
    );
    println!(
        "renombrar: {}",
        sup.rename_worker("cobros", "cobros2")
            .await
            .unwrap()
            .replace('\n', " | ")
    );
    println!(
        "modo/propietario conservado: {}",
        sup.session()
            .run("stat -c '%a %U' /opt/extra/cobros2.ini /opt/extra/cobros.ini 2>&1")
            .await
            .unwrap()
            .stdout
            .replace('\n', " ; ")
    );
    sup.session().disconnect().await;
}
