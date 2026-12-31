# Guía completa de MeerkatGuard

> Uso de cada sección, paso a paso. La misma guía resumida vive dentro de la app en **Guide** (menú lateral).
> Seguridad del producto: ver `SECURITY.md`. Arquitectura: `ARCHITECTURE.md`. MCP: `MCP.md`.

## Qué es MeerkatGuard

Una app de escritorio (macOS/Windows/Linux) que audita, endurece, prueba en entornos
locales con Docker y navegador embebido, y **certifica** tu proyecto antes de subirlo a
producción real. Todo corre en tu máquina: SQLite local, contenedores locales, navegador
local. Nada se despliega por vos.

**Flujo recomendado:** PIN → Settings (IA) → agregar proyecto → Scan → Execution Plan →
Re-Scan → Browser/Lab/Packages → Certification → (opcional) push de fixes a GitHub.

---

## 1. Primer arranque: PIN

1. La primera vez, la app abre en **PIN setup**: elegí un PIN de 4–12 caracteres
   alfanuméricos y confirmalo.
2. El PIN bloquea la app y protege tus claves de IA/GitHub. Se guarda solo el hash
   Argon2id; la clave de desbloqueo vive en memoria y el auto-lock borra el acceso a los
   15 minutos de inactividad.
3. **Olvidaste el PIN:** no hay recuperación posible (sin backdoor). Reconfigurar borra
   las claves guardadas (deberás volver a cargarlas).
4. Para bloquear manualmente: Settings → PIN security → *Lock now*.

Tema visual: **claro por defecto**. El botón naranja intenso (del logo) marca acciones
principales; el botón flotante **Agent** es negro con texto blanco.

---

## 2. Project & Scan (menú principal)

### Agregar un proyecto

1. En el campo de ruta, pegá la carpeta local de tu proyecto (absoluta).
2. *Add project folder*: la app canonicaliza la ruta, detecta el stack
   (Node/Rust/Python/Go/PHP…) y respeta tu `.gitignore` en todos los recorridos.

Podés crear **workspaces ilimitados** y proyectos ilimitados dentro de ellos.

### Pestaña Overview

Resumen ejecutivo de la última iteración: **Found** (skills en rojo), **Fixed**
(arreglos aplicados en el último plan) y **Action Required by You** (cosas que solo
podés hacer vos: rotar una API key filtrada, aceptar términos de Docker Desktop, etc.).
El botón **Re-Scan & Re-Test** repite el ciclo las veces que necesites hasta que todo
quede verde.

### Pestaña Scan

- **Automatic:** evalúa las **25 skills** de seguridad/escalabilidad.
- **Manual:** solo las skills que marques (ideal para re-verificar rápido un área).
- **Run Scan:** recorre el proyecto (respetando `.gitignore`), aplica reglas
  determinísticas en Rust y, si hay proveedor IA, una evaluación complementaria.
- **Veredictos:** `pass` · `fail` · `not_applicable` (la superficie no existe: sin
  webhooks, sin uploads…) · `unknown` (evidencia insuficiente; bloquea certificación).
- Cada hallazgo muestra **evidencia** `ruta:línea` y el detalle redactado (los secretos
  nunca se muestran ni se imprimen en logs).

Las 25 skills cubren: autenticación y control de acceso, hashing de passwords, IDOR,
rutas admin, mass assignment, validación server-side, precios/cupones server-side,
firmas de webhooks, HTTPS/cookies seguras, secretos fuera del browser, fugas en el
historial git, uploads seguros, archivos privados, sobre-exposición de datos, inyección
SQL/NoSQL, XSS, prompt injection, SSRF, command injection/path traversal, CSRF/CORS/
headers, rate limiting, race conditions, dependencias actualizadas, deserialización/
logs/entorno, y resiliencia (pooling, timeouts, health checks, shutdown graceful).

### Pestaña Execution Plan

1. *Generate Plan from Latest Scan*: propone pasos con **diff unificado** por archivo.
   - Con proveedor IA: el agente genera contenidos completos nuevos (validados y
     con diff calculado localmente).
   - Sin proveedor: arreglos determinísticos seguros (secretos hardcodeados →
     variables de entorno, CORS `origin: true` → allowlist por env, flags de cookies,
     quitar `console.log` de credenciales).
2. Revisá cada diff. **Apply** escribe solo rutas dentro del proyecto, guarda backup
   por paso y registra el ref git previo. **Revert** restaura los backups.
3. Nada se aplica sin tu aprobación: ni el agente ni el MCP pueden escribir por su cuenta.

### Pestaña Browser

- **Open Preview Window:** abre tu app corriendo en `localhost:<puerto>` en una ventana
  nativa embebida. *Open Native DevTools* abre las DevTools del WebView (Console,
  Network, Elements… según plataforma; en Linux/WebKitGTK puede no estar disponible y
  se indica en pantalla).
- **Run Browser/HTTP Probes:** chequeos automatizados contra el target:
  - Cookies: flags `Secure`/`HttpOnly`/`SameSite`.
  - Headers: CSP, `X-Frame-Options`, HSTS.
  - XSS: payloads inertes propios (`<script>alert(1)</script>`…) buscando reflexión
    sin escapar.
  - Filtraciones: patrones de claves (`sk-…`, `ghp_…`, Bearer) en cuerpos de respuesta
    (valores redactados).
  - Errores de consola en flujos CDP (login/formularios) con Chrome headless.
- Ojo: la preview embebida (WebView nativo) y el CDP (Chrome externo) son dos cosas
  distintas; el CDP **no** se adjunta a la ventana embebida.

### Pestaña Packages

- **Audit Packages:** lee `package.json`, `Cargo.toml`, `requirements.txt`, `go.mod`
  y compara instalado vs. último en npm/PyPI/Go/crates.io; marca **CVEs** vía OSV.
- **Upgrade with Agent:** corre el comando de actualización allowlistado en tu proyecto
  (con log en vivo) y re-audita. Los cambios que rompen (breaking) aparecen luego como
  pasos del Execution Plan para tu aprobación.

---

## 3. Traffic & Stress Lab (Laboratorio de carga)

Probá tu app **local** bajo carga antes de producción:

1. **Pattern:** Smoke (rápido), Sustained (carga sostenida), Viral Spike (rampa ×10) o
   Soak (resistencia larga).
2. **Concurrent visitors:** slider + número. El máximo efectivo lo deriva tu máquina
   (CPU/RAM/límites) y se muestra en el resultado — no se promete 10 000 en cualquier
   equipo.
3. **Duration** en segundos y **Target URL** (default `http://localhost:…`).
4. **Chaos Check:** inyecta latencia (100–800 ms) y errores 503 frente a tu app de test
   para observar degradación controlada.
5. En vivo: RPS, p50/p95/p99, error rate y buckets por segundo. Si el error rate se
   dispara, el test aborta solo (guardia anti-avalancha).
6. *Send bottleneck to Execution Plan*: el cuello detectado pasa al plan de arreglo.

Seguridad: por defecto solo loopback/contenedores. Un host externo exige confirmación
explícita (nunca cargues servidores que no sean tuyos).

---

## 4. Certification (“Ready for Real Production”)

Los **5 pilares** deben estar en verde sobre el código actual:

1. **Skills Security** — cero `fail`/`unknown` entre skills aplicables.
2. **Up-to-Date Packages** — sin paquetes vencidos con CVE (modo estricto opcional).
3. **Functional + Browser/DevTools Tests** — último test de navegador en verde.
4. **Large-Scale Traffic Performance** — un load test completado dentro de tus umbrales.
5. **Resilience** — health endpoint + pooling/timeouts (skill 25) en verde.

El badge se ata a un **hash del árbol** evaluado: si cambiás código, vence hasta
re-escanear. Podés exportar el reporte (Markdown/JSON): cuando todo está en verde dice
**“This app is ready for real production”**; si no, lista exactamente qué pilar bloquea.

---

## 5. Guide

Esta misma guía dentro de la app, resumida por sección (§§1–8 de la página Guide).

---

## 6. System Requirements (pre-flight)

Detecta SO (macOS/Windows/Linux) y verifica: **Docker o Podman**, **Chrome/Chromium**,
**Git** y los runtimes según tu proyecto (Node/npm/pnpm/yarn/bun, Rust/cargo, Python 3
con uv/pip, Go): presencia, versión, si el servicio corre y si hay update disponible.

- **Install Now / Update / Start Service:** muestran el comando exacto allowlistado
  (`brew`, `winget`, `apt/dnf/pacman`) **antes** de ejecutarlo, sin shell, con log en
  vivo en la consola inferior. Nunca se interpolan strings de shell.
- Docker Desktop puede requerir reinicio o aceptar licencia: esos pasos son manuales.

---

## 7. Settings (todas las configuraciones)

- **Appearance:** tema claro por defecto. El menú lateral se colapsa con el botón «
  (abajo a la izquierda) y recuerda tu elección; el agente se abre/cierra con su botón
  flotante negro.
- **MCP Server:** `meerkat-mcp` expone tus scans/hallazgos a agentes externos por
  Model Context Protocol (stdio; HTTP loopback con token opcional). Herramientas de
  lectura primero; `run_rescan` exige `MEERKATGUARD_MCP_ALLOW_WRITE=1`. Detalle y
  ejemplo de config de cliente en `docs/MCP.md`.
- **AI Providers:** OpenRouter (con modelos gratis), DeepSeek u OpenAI, client
  compatible. La clave se guarda en el **keychain del sistema operativo** (fallback:
  cifrada AES-GCM con clave derivada del PIN). Sin proveedor, los arreglos
  determinísticos siguen disponibles y el escaneo no se bloquea.
- **GitHub:** token fine-grained (Contents + Pull requests read/write), guardado en el
  keychain. *Push fix branch + PR*: sube los archivos del plan aprobado a una branch
  `meerkatguard/fixes-<fecha>` y abre el PR. Nunca automático.
- **PIN security:** bloquear ahora; auto-lock 15 min.
- **Updates:** el updater firmado chequea GitHub Releases (`SNGLL-Labs/meerkatguard`)
  e instala con un clic. Las claves de firma viven como secrets del repo (nunca en código).
- **About:** versión y repo.

---

## 8. Agente (panel derecho)

Botón flotante **Agent** (negro, abajo a la derecha) abre/cierra el panel lateral:

- **Plan:** modo solo lectura — inspecciona, explica y propone Execution Plans.
- **Build:** propone cambios concretos (contenidos nuevos por archivo) como plan;
  la aplicación sigue requiriendo tu aprobación en Project → Execution Plan.
- **Adjuntos (📎, máx. 5):**
  - *Imágenes* (< 2 MB): se envían como visión si el modelo lo soporta, con preview.
  - *Documentos de texto* (.txt/.md/.json/.csv/código…): se envía un extracto
    (≤ 60 000 caracteres) envuelto como **dato no confiable** (anti prompt-injection),
    con secretos redactados. PDFs/binarios: se referencia el archivo por nombre.
  - *Videos:* se registra el archivo (nombre/tipo); los bytes no se mandan al modelo —
    para analizarlos adjuntá frames como imágenes o describí qué inspeccionar.
- Enter envía; Shift+Enter inserta salto de línea.
- Sin proveedor IA configurado, el agente responde indicando que vayas a Settings.

---

## 9. Docker environments & seeding (dentro de Project/Settings vía servicios)

MeerkatGuard levanta contenedores de test **propios** (etiqueta
`meerkatguard.managed=1`): PostgreSQL, MySQL, MariaDB, MongoDB, Redis, Valkey, Nginx
y Caddy en versiones elegidas. La IA puede proponer schemas/configs
(`nginx.conf`, `Caddyfile`, `.env.test`) para tu aprobación, y el seeder sintético
determinístico (misma semilla = mismos datos) carga miles de registros realistas para
exponer consultas lentas con volumen real. El seeding solo toca contenedores
administrados por MeerkatGuard. Docker es el runtime v1 (Bollard); Podman se detecta y
su control llega detrás del socket compatible.

---

## 9b. History (historiales) y Docker

- **History** (menú lateral): rastro de auditoría persistido en SQLite. Cada scan, plan
  generado/aplicado/revertido, acción de Docker y push a GitHub queda registrado con
  proyecto y fecha; filtrando por proyecto se ven también sus scan runs. No hay que
  activarlo: se llena solo a medida que usás la app.
- **Pestaña Docker en Project:** levanta contenedores de test administrados por
  MeerkatGuard (PostgreSQL, MySQL, MariaDB, MongoDB, Redis, Valkey, Nginx, Caddy) con
  versión exacta y puerto loopback; la lista muestra estado/puertos y permite frenarlos.

---

## 10. Problemas frecuentes

| Síntoma | Causa / solución |
|---|---|
| “No AI provider configured” | Settings → AI Providers → guardar clave (keychain). |
| Docker no responde | System Requirements → Start Service (o abrir Docker Desktop). |
| Preview en blanco | Tu app local no está corriendo en ese puerto; levantala y recargá la preview. |
| DevTools no abre (Linux) | WebKitGTK no expone DevTools embebidas; usá las probes CDP. |
| Certificación bloqueada por `unknown` | Falta evidencia en ese skill: corré Browser/Lab o revisá el hallazgo. |
| Load test aborta solo | Error rate sobre el umbral: es la guardia anti-avalancha funcionando. |
| Olvidé el PIN | Sin recuperación posible: re-configurar (se pierden las claves guardadas). |
| `cargo build` muestra otra web en la ventana | Binarios sin la feature `custom-protocol` cargan la devUrl (`localhost:3000`). Usá `cargo tauri dev` o `cargo build --release --features tauri/custom-protocol`. |

## 11. Desarrollo (desde el repo)

```bash
cargo test                    # core + MCP (31+ tests)
cd web && npm install && npm run build   # frontend estático a web/out
cd ../apps/desktop && cargo tauri dev    # dev con hot-reload (usa devUrl)
# o binario release embebido:
cargo build --release --features tauri/custom-protocol
```

Skills propias: copiá un `skills/*.md`, ajustá el frontmatter YAML y tus criterios
pass/fail; la app los carga al inicio (overrides de usuario en el data-dir de la app).
