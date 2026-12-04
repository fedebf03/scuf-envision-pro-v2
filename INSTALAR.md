# Instalar SCUF ENVISION PRO v2 en otra PC

Guía para dejar el programa funcionando en una PC nueva, con un SCUF Envision Pro **por cable**.

## 1. Requisitos

| Qué | Para qué | Cómo |
|---|---|---|
| Windows 10/11 x64 | — | — |
| **Drivers de SCUF** | Sin ellos no existe `\\.\ScufOneCtl0` y no se pueden inyectar botones | Instalar **iCUE 5** una vez (instala *SCUF HID Drivers*), o el paquete oficial "Envision Driver (Without iCUE)" de SCUF |
| iCUE instalado (opcional) | El programa toma de ahí la **foto real del control** (`devices\envision_pro.rcc`). Sin iCUE usa un dibujo | Puede quedar instalado; solo tiene que estar **cerrado** |

> iCUE y el programa usan el mismo canal del control: **nunca los dos abiertos a la vez**. Cerrar iCUE desde la bandeja → *Quit* (cerrar la ventana no alcanza).

## 2. Copiar el programa

**Opción rápida:** descargar `SCUF-ENVISION-PRO-v2.zip` de *Releases* en GitHub (o copiar `SCUF ENVISION PRO v2.exe` e `instalar.ps1` a una misma carpeta), descomprimir y ejecutar `instalar.ps1` (clic derecho → *Ejecutar con PowerShell*). Instala el programa en `%LOCALAPPDATA%\Programs`, crea los accesos directos y desactiva la suspensión selectiva de USB. Si SmartScreen avisa al abrirlo: *Más información → Ejecutar de todas formas*. Si no, a mano:

1. Copiar `SCUF ENVISION PRO v2.exe` a una carpeta, por ejemplo `C:\SCUF`.
2. Crear un acceso directo en el escritorio (clic derecho → Enviar a → Escritorio). Desde PowerShell:

```powershell
$ws = New-Object -ComObject WScript.Shell
$l = $ws.CreateShortcut("$([Environment]::GetFolderPath('Desktop'))\SCUF ENVISION PRO v2.lnk")
$l.TargetPath = "C:\SCUF\SCUF ENVISION PRO v2.exe"
$l.Save()
```

No necesita instalación ni permisos de administrador.

## 3. Evitar que el control se caiga (importante)

El control vuelve solo a *modo hardware* si Windows suspende su puerto USB, y en ese modo las paletas dejan de mandar macros. El programa lo detecta y re-sincroniza en ~1 s, pero conviene evitarlo:

**a) Desactivar la suspensión selectiva de USB** (PowerShell normal, sin admin):

```powershell
powercfg /setacvalueindex SCHEME_CURRENT 2a737441-1930-4402-8d77-b2bebba308a3 48e6b7a6-50f5-4782-a5d4-53bb8f07e226 0
powercfg /setdcvalueindex SCHEME_CURRENT 2a737441-1930-4402-8d77-b2bebba308a3 48e6b7a6-50f5-4782-a5d4-53bb8f07e226 0
powercfg /setactive SCHEME_CURRENT
```

Equivalente gráfico: Panel de control → Opciones de energía → Cambiar la configuración del plan → Configuración avanzada → *Configuración de USB* → *Configuración de suspensión selectiva de USB* → **Deshabilitado**.

Para volver atrás, repetir los comandos con `1` al final en lugar de `0`.

**b) Que Windows no apague el control** (Administrador de dispositivos):
para cada entrada del control (*Dispositivo compuesto USB* y *Dispositivo de entrada USB* con `VID_2E95&PID_434D`) → Propiedades → **Administración de energía** → destildar *Permitir que el equipo apague este dispositivo para ahorrar energía*.

**c) Conectar el control a un puerto USB de la placa** (atrás del gabinete), no a un hub o adaptador frontal.

## 4. Primer arranque

1. Cerrar iCUE.
2. Abrir el programa: en **Inicio** debe decir *Conectado*.
3. **Ajustes → Juegos protegidos → Restaurar lista recomendada.** Con esos juegos abiertos (FC, Battlefield, Apex, CoD, Valorant, Fortnite, antitrampas EA/BattlEye/EAC) el programa suelta el control.
4. Opcional, en **Ajustes**: *Iniciar con Windows* e *Iniciar minimizado*.

## 5. Llevar la configuración de una PC a otra

Toda la configuración vive en `%APPDATA%\ScufMacros\config.json` (con copias diarias de los últimos 7 días en `backups\`): perfiles, asignaciones, biblioteca de macros, ajustes del control y juegos protegidos. Hay dos formas de pasarla:

- **Todo junto:** copiar `config.json` a la misma ruta en la PC nueva, con el programa cerrado.
- **Por partes:**
  - **Macros** → Exportar / Importar (`.scufmacros`).
  - **Perfiles** → Exportar / Importar (`.scufperfil`).

## 6. Si algo falla

| Síntoma | Qué hacer |
|---|---|
| *Buscando control…* | Cable conectado, drivers de SCUF instalados (paso 1), iCUE cerrado |
| *iCUE abierto* | Cerrar iCUE desde la bandeja → *Quit* |
| Varios controles | Cada uno aparece en *Controles* (menú lateral); nombre, perfil y ajustes se guardan por control en la página *Control* |
| Receptor inalámbrico | Funciona igual que por cable. Si el control se conectó alguna vez por cable en esa PC, por receptor se reconoce como el mismo (mismo nombre, perfil y ajustes); si no, aparece como un control nuevo. Si falla, *Ajustes → Copiar diagnóstico* |
| Aparece *"Control re-sincronizado"* seguido | Revisar el paso 3 y mirar `%APPDATA%\ScufMacros\eventos.log` (anota cada caída, re-sincronización y reconexión con la hora) |
| Las paletas no hacen nada después de cerrar el programa a la fuerza | Reconectar el cable, o abrir el programa y salir desde la bandeja (vuelve el control a modo hardware) |
| No vibra | Abrir y cerrar el programa una vez; la vibración se habilita al conectar |

## 7. Compilar desde el código (opcional)

Con [Rust](https://rustup.rs) instalado (toolchain MSVC):

```powershell
cd scuf-rs
cargo build --release
# resultado: scuf-rs\target\release\scuf-envision-pro-v2.exe
```

El protocolo y los hallazgos técnicos están en `HALLAZGOS.md`.
