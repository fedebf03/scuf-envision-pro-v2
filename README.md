# SCUF ENVISION PRO v2

Macros multi-botón para el **SCUF Envision Pro** (`2E95:434D`) en Windows, hablando directo con el driver de SCUF: sin iCUE, sin ViGEm y sin reemplazar drivers. La paleta se lee del control y la macro se inyecta en el mismo "Xbox 360 Controller" que ven los juegos, sumada a lo que apretás físicamente (~1-3 ms).

## Qué hace

- **Macros en P1–P4, S1/S2 y G1–G5**: secuencias de botones, gatillos y sticks con línea de tiempo, rampas, "hasta soltar", turbo, toggle, shift, remap y teclas/mouse.
- **Disparadores**: presionar, soltar, toque, mantener, doble toque.
- **Perfiles** por juego (cambian solos con la ventana activa) o desde el control (S1+S2 un segundo), con color de tira por perfil.
- **Biblioteca de macros** con importar/exportar (`.scufmacros`, `.scufperfil`), grabadora y prueba en el control.
- **Ajustes del control**: color, brillo y efectos de luz (fijo, respirar, arcoíris, alternar, batería, reactivo), vibración, curvas y zonas muertas de sticks y gatillos, eco y auto-apagado, medición de drift.
- **Varios controles a la vez**, cada uno por cable o por su receptor inalámbrico; el mismo control se reconoce de las dos formas.
- **Macros propias por control**: en *Botones*, cada control usa su perfil (botón *Perfil propio*) o el automático.
- **Modo mouse**: acción asignable en *Botones* a cualquier botón y por perfil (cada control decide si lo usa). Un toque lo activa: stick izquierdo mueve el puntero con aceleración, L2/R2 clic izquierdo/derecho, stick derecho scroll.
- **Robusto**: verifica el modo del control cada 2 s y re-sincroniza solo, reconecta, el motor se reinicia si falla, registro en `eventos.log`.
- **Juegos protegidos**: con FC, Battlefield, Apex, CoD, Valorant, Fortnite o un antitrampas abierto suelta el control (o se cierra).
- Bandeja del sistema, inicio con Windows, deshacer/rehacer, copias diarias de la configuración.

## Instalar

1. **Drivers de SCUF**: instalar iCUE 5 una vez (trae *SCUF HID Drivers*) o el "Envision Driver (Without iCUE)" de SCUF. iCUE puede quedar instalado (de ahí se toma la foto del control), pero **cerrado** (bandeja → Quit).
2. Descargar `SCUF-ENVISION-PRO-v2.zip` de [**Releases**](../../releases/latest) y descomprimirlo.
3. Clic derecho en `instalar.ps1` → **Ejecutar con PowerShell**. Instala en `%LOCALAPPDATA%\Programs`, crea accesos directos en el escritorio y el menú Inicio y desactiva la suspensión selectiva de USB. No pide administrador.
4. Abrir **SCUF ENVISION PRO v2**. Si Windows SmartScreen avisa (el exe no está firmado): *Más información → Ejecutar de todas formas*.
5. En **Ajustes → Juegos protegidos → Restaurar lista recomendada**.

Guía completa, pasar la configuración a otra PC y solución de problemas: [INSTALAR.md](INSTALAR.md).

## Antitrampas

El programa no se oculta ni se inyecta en otros procesos: usa el mismo canal del driver que iCUE. Juegos como EA FC (Javelin) prohíben el software de macros, así que con un juego de la lista de protegidos el programa suelta el control. Usar macros solo en juegos que lo permitan.

## Compilar

Requiere [Rust](https://rustup.rs) con toolchain MSVC.

```powershell
cd scuf-rs
cargo test
cargo build --release   # scuf-rs\target\release\scuf-envision-pro-v2.exe
```

Opciones de línea de comandos: `--minimized`, `--preview` (solo interfaz, no toca el control), `--page=<home|buttons|macros|device|monitor|profiles|settings>`, `--stress N` (prueba de resistencia, resultado en `eventos.log`).

Para publicar una versión: subir la versión en `scuf-rs/Cargo.toml`, crear un tag `vX.Y.Z` y pushearlo; GitHub Actions compila y adjunta el zip al release.

## Estructura

| Ruta | Contenido |
|---|---|
| `scuf-rs/` | La aplicación (Rust, egui) |
| `instalar.ps1` | Instalador para el usuario actual |
| `HALLAZGOS.md` | Protocolo del control: modos, comandos Bragi, inyección, propiedades, RGB |
| `INSTALAR.md` | Guía de instalación y problemas comunes |
| `PLAN.md` | Plan de mejoras y estado |
| `re/` | Scripts de investigación (Frida, sondas HID) |
| `legacy/` | Primera versión en Python |

Configuración del usuario: `%APPDATA%\ScufMacros\config.json` (copias en `backups\`, registro en `eventos.log`).
