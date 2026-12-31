"use client";

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
      <h2 className="text-base font-bold">{title}</h2>
      <div className="mt-2 space-y-2 text-sm leading-relaxed text-slate-600">{children}</div>
    </section>
  );
}

export default function GuidePage() {
  return (
    <div className="mx-auto max-w-3xl">
      <h1 className="text-2xl font-bold">Guía de uso de MeerkatGuard</h1>
      <p className="mt-1 text-sm text-slate-500">
        Guía completa sección por sección. Versión extendida en el repo: <code>docs/GUIA.md</code>.
      </p>

      <div className="mt-4 grid gap-3">
        <Section title="1. Flujo general (empezá acá)">
          <ol className="list-decimal space-y-1 pl-5">
            <li><strong>PIN (primer arranque):</strong> creá tu PIN de 4–12 caracteres y confirmalo. Bloquea la app y protege tus claves de IA/GitHub. Si lo olvidás, hay que re-configurar (sin backdoor).</li>
            <li><strong>Settings:</strong> cargá tu proveedor de IA (OpenRouter/DeepSeek/OpenAI) — es opcional pero recomendado.</li>
            <li><strong>Project &amp; Scan:</strong> agregá tu proyecto local y corré un <em>Scan</em>.</li>
            <li><strong>Execution Plan:</strong> generá el plan de arreglo, revisá los diffs y aplicá solo lo que apruebes.</li>
            <li><strong>Re-Scan &amp; Re-Test:</strong> repetí hasta que ningún skill aplicable quede en rojo.</li>
            <li><strong>Browser / Lab / Packages:</strong> probes en vivo, prueba de carga y auditoría de dependencias.</li>
            <li><strong>Certification:</strong> cuando los 5 pilares estén en verde, exportá el reporte “Ready for Real Production”.</li>
            <li><strong>GitHub (Settings):</strong> empujá los fixes aprobados como branch + PR, nunca automático.</li>
          </ol>
        </Section>

        <Section title="2. Project & Scan">
          <p><strong>Agregar proyecto:</strong> pegá la ruta de la carpeta local (respetando <code>.gitignore</code>) y hacé clic en <em>Add project folder</em>. Se detecta el stack (Node/Rust/Python/Go…).</p>
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Overview:</strong> resumen por iteración — Found (fallos), Fixed (arreglos aplicados) y <em>Action Required by You</em> (ej. rotar una API key filtrada).</li>
            <li><strong>Scan:</strong> modo <em>Automatic</em> evalúa las 25 skills; <em>Manual</em> solo las que marques. Veredictos: <code>pass</code>, <code>fail</code>, <code>not_applicable</code> (la superficie no existe en tu proyecto) y <code>unknown</code> (evidencia insuficiente — bloquea certificación). Cada hallazgo cita evidencia <code>archivo:línea</code>.</li>
            <li><strong>Execution Plan:</strong> <em>Generate Plan</em> propone pasos con diff unificado (IA si hay proveedor; si no, arreglos determinísticos seguros: secretos→variables de entorno, CORS, cookies, logs). <em>Apply</em> escribe solo rutas del proyecto y guarda backup; <em>Revert</em> restaura. Nada se aplica sin tu clic.</li>
            <li><strong>Browser:</strong> <em>Open Preview Window</em> abre tu app local (<code>localhost:puerto</code>) en una ventana nativa (DevTools con <em>Open Native DevTools</em>). <em>Run Browser/HTTP Probes</em> corre chequeos automatizados: flags de cookies, headers (CSP/HSTS), reflexión XSS con payloads inertes y claves filtradas en respuestas.</li>
            <li><strong>Packages:</strong> <em>Audit</em> compara versiones instaladas contra npm/PyPI/Go/crates.io y marca CVEs (OSV). <em>Upgrade with Agent</em> ejecuta el comando allowlist en tu proyecto y re-audita.</li>
          </ul>
        </Section>

        <Section title="3. Traffic & Stress Lab">
          <p>Probá tu app local bajo carga real, sin tocar producción:</p>
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Pattern:</strong> Smoke (corto), Sustained, Viral Spike (rampa ×10) o Soak (larga duración).</li>
            <li><strong>Concurrent visitors:</strong> slider + número; el tope real depende de tu máquina (se muestra el efectivo usado).</li>
            <li><strong>Chaos Check:</strong> inyecta latencia y errores 503 frente a tu app de test para ver cómo degrada.</li>
            <li>Verás RPS, p50/p95/p99 y error rate en vivo. Si hay un cuello de botella, <em>Send bottleneck to Execution Plan</em> lo manda al plan de arreglo. Solo se permiten targets locales/containers por defecto; un host externo exige confirmación explícita del nombre.</li>
          </ul>
        </Section>

        <Section title="4. Certification">
          <p>Los 5 pilares: Skills de Seguridad, Packages al día, Tests de navegador, Performance bajo carga y Resiliencia. Exigí todo en verde sobre el <strong>árbol de código actual</strong>: cualquier cambio invalida el badge hasta re-escanear (el reporte guarda el hash del árbol evaluado). Al completar, descargá el reporte Markdown o JSON: <em>“This app is ready for real production”</em>.</p>
        </Section>

        <Section title="4b. History (historiales)">
          <p>En el menú lateral, <strong>History</strong> muestra el rastro de auditoría persistido en SQLite local:
          cada scan, plan generado/aplicado/revertido, acción de Docker y push a GitHub, con proyecto y fecha.
          Filtrá por proyecto para ver también sus scan runs (estado y hash del árbol). Se llena solo, a medida que usás la app.</p>
          <p>En la pestaña <strong>Docker</strong> de Project levantás entornos de test locales (PostgreSQL, MySQL,
          MariaDB, MongoDB, Redis, Valkey, Nginx, Caddy) con versión exacta, puertos loopback y credenciales de test;
          podés verlos en la lista y frenarlos. Solo se administran contenedores creados por MeerkatGuard.</p>
        </Section>

        <Section title="5. System Requirements">
          <p>Pre-flight de tu máquina: Docker/Podman, Chrome/Chromium, Git y los runtimes de tu proyecto (Node/pnpm/yarn/bun, Rust, Python/uv, Go). Muestra versión instalada vs. estado del servicio. <em>Install Now / Update / Start Service</em> muestran el comando exacto (brew/winget/apt…) antes de correrlo, con log en vivo. Docker Desktop puede pedir reinicio/aceptar licencia: eso se hace a mano.</p>
        </Section>

        <Section title="6. Settings (todas las configuraciones)">
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Appearance:</strong> tema claro por defecto; el menú se colapsa con « (queda guardado).</li>
            <li><strong>MCP Server:</strong> snippet para conectar agentes externos vía <code>meerkat-mcp</code> (ver <code>docs/MCP.md</code>). Lectura primero; escritura gateada.</li>
            <li><strong>AI Providers:</strong> OpenRouter (modelos gratis), DeepSeek u OpenAI. La clave va al keychain del SO, nunca en texto plano.</li>
            <li><strong>GitHub:</strong> token fine-grained (Contents + Pull requests). <em>Push fix branch + PR</em> sube los archivos del plan aprobado a una branch nueva — nunca automático.</li>
            <li><strong>PIN:</strong> lock inmediato; auto-lock a los 15 min (borra la clave en memoria).</li>
            <li><strong>Updates:</strong> chequea GitHub Releases con el updater firmado e instala con un clic.</li>
          </ul>
        </Section>

        <Section title="7. Agente (panel derecho)">
          <p>Botón flotante <strong>Agent</strong> (negro, abajo a la derecha) → panel que se abre/cierra:</p>
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Plan:</strong> solo lectura — inspecciona y propone planes, no modifica nada.</li>
            <li><strong>Build:</strong> propone cambios concretos como Execution Plan; se aplican solo con tu aprobación en Project.</li>
            <li><strong>Adjuntos 📎:</strong> imágenes (visión si el modelo lo soporta), documentos (extracto de texto como dato no confiable) y videos (referencia por nombre — para analizarlos, adjuntá frames como imágenes). Máx. 5 por mensaje.</li>
            <li>Enter envía (Shift+Enter salto de línea). Sin proveedor configurado, el agente te avisa que vayas a Settings.</li>
          </ul>
        </Section>

        <Section title="8. Errores frecuentes">
          <ul className="list-disc space-y-1 pl-5">
            <li><em>No AI provider configured:</em> completá Settings → AI Providers y guardá la clave.</li>
            <li><em>Docker no corre:</em> System Requirements → Start Service (o abrí Docker Desktop).</li>
            <li><em>Preview en blanco:</em> tu app local debe estar corriendo en el puerto que pusiste en Browser.</li>
            <li><em>Certificación bloqueada por “unknown”:</em> ese skill necesita evidencia (probá Browser/Lab o revisá el hallazgo).</li>
            <li><em>Olvidé el PIN:</em> no hay recuperación; re-configurar borra las claves guardadas.</li>
          </ul>
        </Section>
      </div>
    </div>
  );
}
