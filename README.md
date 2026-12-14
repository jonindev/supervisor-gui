# Supervisor GUI

Aplicación de escritorio (Linux · Windows · macOS) para **gestionar [supervisord](http://supervisord.org/) de un servidor remoto por SSH** desde una interfaz gráfica ligera.

Permite ver el estado de los *workers* (programas de supervisor) y del servidor, consultar logs en vivo, iniciar/detener/reiniciar procesos y crear, editar, renombrar o eliminar workers sin entrar por terminal.

> **Sin agente**: no se instala nada en el servidor. Basta con acceso SSH y `supervisorctl` disponible.

---

## Índice
- [Características](#características)
- [Requisitos](#requisitos)
- [Instalación y desarrollo](#instalación-y-desarrollo)
- [Uso](#uso)
- [Arquitectura](#arquitectura)
- [Seguridad](#seguridad)
- [Pruebas](#pruebas)
- [Publicación de versiones](#publicación-de-versiones)
- [Límites conocidos](#límites-conocidos)

---

## Características

**Conexión**
- Autenticación por **ssh-agent** (OpenSSH, o Pageant en Windows), por **contraseña** o por **clave privada** (con passphrase opcional).
- Lee `~/.ssh/config`: alias de host, usuario, puerto e `IdentityFile`.
- Verificación de host con `known_hosts`: pide confirmar la huella la primera vez y **bloquea la conexión si la clave cambia** (posible MITM).
- Privilegios: sin elevar, `sudo -n` (NOPASSWD) o `sudo -S` con contraseña.
- Perfiles de conexión guardados (nunca contraseñas) y reconexión con un clic.

**Monitorización**
- Servidor: CPU, memoria, swap, disco, carga (1/5/15 min), uptime, kernel y hostname.
- Por worker: estado, PID, uptime, CPU %, memoria (RSS), hilos, procesos hijos e histórico en gráficas SVG.
- El refresco se pausa automáticamente cuando la ventana está oculta.

**Logs**
- `stdout`/`stderr` de cada worker y log principal de supervisord, con filtro y actualización en vivo (polling cada 2 s).

**Gestión de workers**
- Iniciar, detener, reiniciar y limpiar logs.
- **Crear, editar, renombrar y eliminar** workers editando los `.conf` del servidor.
- Cada cambio se valida antes de escribir y se aplica con `reread` + `update`; si supervisord rechaza la configuración se hace **rollback** automático. Al eliminar o editar se deja una copia `.bak`.

**Servidor**
- `supervisorctl reload`, `systemctl restart supervisor` e iniciar/detener/reiniciar todos los procesos.
- Autodetección de `supervisorctl`, directorio de configuración (`/etc/supervisor/conf.d` en Debian/Ubuntu, `/etc/supervisord.d` en RHEL), servicio y versión; todo ajustable en *Ajustes*.

## Requisitos

| Para | Necesitas |
|---|---|
| Usar la app | Acceso SSH a un servidor **Linux** con supervisord |
| Compilar | Rust estable (edición 2024), Node 20+ |
| Linux (compilación) | `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf` |

## Instalación y desarrollo

```bash
pnpm install
pnpm tauri dev      # modo desarrollo (abre la ventana de la app)
pnpm tauri build    # genera el instalador para tu sistema operativo
pnpm check          # comprobación de tipos del frontend (svelte-check)
```

> Usa siempre `pnpm tauri dev`. Con `pnpm dev` la interfaz se abre en el navegador, donde no existe el puente con Rust, y toda operación fallará con un aviso.

## Uso

1. Abre la app e indica **host** (IP, dominio o alias de `~/.ssh/config`), usuario, puerto y método de autenticación.
2. Si el usuario no es root, elige el modo de privilegios (`sudo -n` o `sudo -S`).
3. La primera vez se muestra la huella del servidor: confírmala para guardarla en `known_hosts`.
4. Se abre el *dashboard*. Pulsa un worker para ver su detalle, logs y configuración, o usa el botón de nuevo worker.
5. Si la autodetección falla (rutas no estándar, `supervisorctl -c …`), corrígelo en **Ajustes**.

## Arquitectura

```
supervisor-gui/
├── crates/sv-core/      Núcleo en Rust (sin dependencia de Tauri)
│   ├── src/ssh.rs         Sesión SSH (russh), auth, known_hosts, sudo
│   ├── src/supervisor.rs  Operaciones sobre supervisord y ficheros .conf
│   ├── src/parse.rs       Parsers de supervisorctl, /proc y .conf (con tests)
│   ├── src/error.rs       Error serializable para el frontend
│   └── examples/          smoke, configs_check, sudo_check
├── src-tauri/           Capa fina de comandos Tauri 2 (estado + invoke handlers)
├── src/                 Frontend Svelte 5
│   ├── lib/api.ts         Wrappers tipados de `invoke`
│   ├── lib/store.svelte.ts  Estado global (conexión, polling, toasts)
│   └── components/        Connect, Dashboard, WorkerTable, LogViewer, …
└── .github/workflows/   Compilación de instaladores
```

**Flujo**: componente Svelte → `api.ts` (`invoke`) → comando en `src-tauri/src/lib.rs` → método de `Supervisor` en `sv-core` → comando remoto por SSH.

**Consumo mínimo**
- Una única conexión SSH persistente; cada operación abre un canal `exec` corto (sin PTY ni shell interactiva).
- Cada refresco ejecuta **un solo comando** remoto que devuelve `/proc`, `supervisorctl status`, etc.
- La CPU por worker se calcula con deltas de `/proc/<pid>/stat` entre refrescos, sumando los procesos hijos.
- Frontend sin librerías de UI ni de gráficas (≈33 KB gzip); las gráficas son SVG propios.

**Añadir una funcionalidad**: método en `sv-core` → `#[tauri::command]` en `src-tauri/src/lib.rs` y registro en `generate_handler!` → wrapper y tipos en `src/lib/api.ts`. Las estructuras se serializan en *camelCase*; los tipos TypeScript se mantienen a mano.

## Seguridad

- **Las contraseñas no se guardan en disco.** Los perfiles (`profiles.json` en el directorio de configuración de la app) solo contienen host, puerto, usuario, método de autenticación, ruta de la llave y modo sudo.
- **Tampoco se conservan en la interfaz.** Tras conectar, el formulario se vacía y el *store* solo retiene los parámetros sin credenciales. Si la conexión se pierde y hacía falta contraseña, passphrase o contraseña de sudo, **se vuelven a pedir** (con ssh-agent o llave sin passphrase la reconexión es directa).
- **En el backend** las credenciales se sobrescriben con ceros (`zeroize`) en cuanto termina el intento de conexión. Solo la contraseña de sudo permanece en memoria durante la sesión —es necesaria para cada comando—, protegida con `Zeroizing` y borrada al cerrarse la sesión; el buffer enviado por stdin a `sudo -S` también se borra tras el envío. Esa contraseña viaja por stdin, nunca en la línea de comandos del servidor.
- Limitación: el borrado es *best-effort*. Las copias intermedias del IPC de Tauri, de la deserialización JSON y de la librería SSH (`russh`) quedan fuera de nuestro control, así que un volcado de memoria del proceso podría contener restos de credenciales.
- Los nombres de proceso y las rutas se validan y se escapan antes de llegar a la shell remota; solo se escribe dentro del directorio de configuración configurado.
- La CSP de la ventana solo permite comunicación con el backend (`ipc:`); el frontend no hace llamadas de red.
- Los permisos de Tauri se limitan a `core:default`.

## Pruebas

```bash
cargo test -p sv-core                      # tests unitarios del núcleo (parsers, validación)
cargo test -p sv-core parse::tests::<nombre>   # un test concreto
```

Prueba de humo contra un servidor real, sin GUI:

```bash
SV_HOST=1.2.3.4 SV_PORT=22 SV_USER=deploy SV_PASS=... cargo run -p sv-core --example smoke
```

> ⚠️ Crea y elimina workers temporales (`sleeper`/`napper`). No la ejecutes contra producción.

## Publicación de versiones

El workflow `.github/workflows/release.yml` compila instaladores para Linux, Windows y macOS (Intel y Apple Silicon) al subir un tag `vX.Y.Z` (o manualmente con *workflow_dispatch*), ejecuta `cargo test -p sv-core` y crea un *release* en borrador.

```bash
git tag v0.1.0 && git push origin v0.1.0
```

## Límites conocidos

- Los servidores objetivo deben ser Linux; no hay soporte de `ProxyJump`.
- Los logs se leen por polling con `supervisorctl tail`; no hay streaming real.
- Las contraseñas no se persisten (se podría integrar el llavero del SO con `keyring`); por eso se piden de nuevo al reconectar.
- Si el servidor anuncia un algoritmo de clave distinto al guardado en `known_hosts`, se pedirá confirmar de nuevo.
- Los instaladores no están firmados: Windows SmartScreen y macOS Gatekeeper mostrarán avisos.
