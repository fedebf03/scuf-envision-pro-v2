# SCUF Envision Pro: macros por driver, sin iCUE

Hallazgos de ingeniería inversa (2026-12-03). Control **por cable**, VID `0x2E95`, PID `0x434D`.

## Resultado

Las paletas, los botones laterales y las G-keys disparan macros con **1–3 ms** de la paleta a XInput, sin iCUE, sin ViGEm y sin cambiar el driver. El juego sigue leyendo el pad nativo. Las macros se inyectan en el propio driver de SCUF y se **suman** a lo que se aprieta físicamente.

## Interfaces del dispositivo

| Interfaz | Qué es |
|---|---|
| `MI_00` | Audio (Scuf Audio) |
| `MI_03` | "SCUF ENVISION Controller" (clase System, driver de SCUF). Expone `\\.\ScufOneCtl0` |
| `MI_04 & Col01` | HID consumer control |
| `MI_04 & Col02` | HID headset |
| `MI_04 & Col03` | HID vendor (`0xFF42`): **canal de comandos** (escritura, 64 bytes) |
| `MI_04 & Col04` | HID vendor: **entrada de botones extra** en modo software (lectura) |

Rutas de ejemplo (la instancia `9&21192933` cambia entre PCs; `scuf_macros.py` las busca con `CM_Get_Device_Interface_ListW`):
```
\\?\hid#vid_2e95&pid_434d&mi_04&col03#9&21192933&0&0002#{4d1e55b2-f16f-11cf-88cb-001111000030}
\\?\hid#vid_2e95&pid_434d&mi_04&col04#9&21192933&0&0003#{4d1e55b2-f16f-11cf-88cb-001111000030}
```

## Modo software / hardware (Col03)

Escritura (`WriteFile`) de 64 bytes, completada con ceros:

| Comando | Bytes | Respuesta en Col03 |
|---|---|---|
| Modo software | `02 08 01 03 00 02` | `01 00 01` |
| Keepalive (cada 5 s) | `02 08 12` | `01 00 12` |
| Modo hardware | `02 08 01 03 00 01` | — |

- **En modo software** las paletas dejan de mapearse a botones nativos y se reportan por Col04. Los botones normales (A, LB, sticks…) siguen funcionando.
- **Al salir** hay que volver a modo hardware. Si no, las paletas quedan muertas hasta reconectar el control.

## Entrada de botones extra (Col04)

Reporte de lectura: `03 00 02 b3 b4 b5 b6 …`. Filtrar por `buf[0] == 0x03` y `buf[2] == 0x02`.

- **Byte 5:** paletas y laterales.
- **Byte 6:** G-keys.
- **Bytes 3–4:** reflejan los botones nativos con otra máscara (A = `0x20` en el byte 3). No se usan.
- **Al soltar**, llega `03 00 02` con el resto en cero.

| Botón | Byte | Bit | Máscara 16 bits (`b5 \| b6<<8`) |
|---|---|---|---|
| P1 | 5 | `0x04` | `0x0004` |
| P2 | 5 | `0x08` | `0x0008` |
| P3 | 5 | `0x10` | `0x0010` |
| P4 | 5 | `0x20` | `0x0020` |
| S1 (lateral) | 5 | `0x40` | `0x0040` |
| S2 (lateral) | 5 | `0x80` | `0x0080` |
| G1 | 6 | `0x04` | `0x0400` |
| G2 | 6 | `0x08` | `0x0800` |
| G3 | 6 | `0x10` | `0x1000` |
| G4 | 6 | `0x20` | `0x2000` |
| G5 | 6 | `0x40` | `0x4000` |

Los nombres los asignó el usuario con `identificar_botones.py` (quedan en `botones.json`). El evento de Col04 llega en el mismo ms que el botón nativo por XInput (medido: 14178 contra 14180 ms).

## Inyección de botones (`\\.\ScufOneCtl0`)

Igual que iCUE:

1. `DeviceIoControl(h, 0x22E848, NULL, 0, out, 64, …)`. Devuelve el **número de serie** en UTF-16 (`1cb5124700010217`), no el estado del pad. No se probó si hace falta llamarlo antes de cada envío; se mantiene porque iCUE lo hace.
2. `WriteFile(h, report, 20)`: reporte con formato XUSB (Xbox 360):

```
byte 0-1   00 00
byte 2-3   botones, little-endian
           0x0001 Up    0x0002 Down  0x0004 Left  0x0008 Right
           0x0010 Start 0x0020 Back  0x0040 L3    0x0080 R3
           0x0100 LB    0x0200 RB    0x0400 Guide
           0x1000 A     0x2000 B     0x4000 X     0x8000 Y
byte 4-5   LT, RT (u8)
byte 6-13  LX, LY, RX, RY (int16)
byte 14-19 relleno
```

**Gatillos y sticks:** se ignoran salvo que antes se mande un `WriteFile` de **12 bytes** en el mismo handle, también precedido del IOCTL. Son seis `u16` LE, uno por eje, en el orden **LX, LY, RX, RY, LT, RT**. Un valor distinto de 0 hace que ese eje se tome del reporte; con 0, vuelve al físico. iCUE usa `00…00 01 00 00 00` para LT. Se mapeó bit por bit con `re/analog_flags.py`. Los valores llegan exactos a XInput (LX=20000 → 20000). No se probó si con el eje habilitado lo inyectado se mezcla con lo físico o lo reemplaza.

Los botones (bytes 2–3) no necesitan la escritura de 12 bytes y siempre se suman a lo físico.

- **Soltar:** se manda el reporte con botones en `0`.
- **Se suma al estado físico, no lo pisa** (`re/merge_test.py`): con LB apretado y el stick en movimiento, inyectar X da `0x4100` (LB+X) y el stick no se corta.
- **Precisión:** una macro X → A → B de 40 ms por paso y 20 ms de pausa salió exacta. Paleta → primer botón en XInput: 1–3 ms.

## Memoria interna del control (perfiles de hardware)

Capturado con Frida mientras iCUE guardaba un perfil en "Modo de memoria del dispositivo" (`re/hook_bragi.js`, `re/capture_save.py`, `re/save2.jsonl`).

**Comandos Bragi en Col03:**

| Comando | Para qué |
|---|---|
| `02 08 0d <slot> <id_lo> <id_hi>` | abrir archivo |
| `02 08 09 <slot>` | tamaño del archivo |
| `02 08 08 <slot>` | leer |
| `02 08 05 <slot>` | cerrar |
| `02 08 06 <slot> <len u32 LE> <datos…>` | empezar un bloque de escritura (hasta 0x200 bytes) |
| `02 08 07 <slot> <datos…>` | continuar el bloque |
| `02 08 0b <id>` | crear archivo |
| `02 08 0c <id>` | borrar archivo |
| `02 08 01 <prop> 00 <valor>` | escribir propiedad |
| `02 08 02 <prop>` | leer propiedad |

Las respuestas llegan por Col03 como `01 00 <cmd> …`.

**Archivos de un perfil:**

| Archivo | Contenido |
|---|---|
| `0x07`, `0x08`, `0x09` | Cabecera de cada perfil (3 slots): lista de archivos y nombre ("ENVISION PRO Default file 1") |
| `0x6d60` | Copia del perfil de iCUE: XML (cereal) comprimido con zlib, tras la cabecera `0b b1 02 00 00 34 18`. Solo sirve para que iCUE restaure la interfaz; el firmware no lo ejecuta |
| `0x6d62`–`0x6d67` | Una acción por botón: `6e 07 05 00 00 00 00 00 XX 00` (10 bytes) |
| `0x6d68` | Tabla botón → archivo de acción: `2d 00 00 00` + entradas `<id botón u32> <archivo u16> 61 00` |
| `0x6d69` | `af 0b` + banderas por botón |
| `0x6d7f` / `0x6d80` | Propiedades de sticks y gatillos, y curvas |

**IDs de botón:**

| Botón | ID |
|---|---|
| P1 | `0x112` |
| P2 | `0x113` |
| P3 | `0x114` |
| P4 | `0x115` |
| S1 | `0x116` |
| S2 | `0x117` |

Las G-keys no aparecen en la tabla.

**Valor `XX` (tipo de acción `05` = botón del control):**

| Botón destino | `XX` |
|---|---|
| A | `00` |
| B | `01` |
| X | `02` |
| Y | `03` |
| LB | `06` |
| RB | `07` |

Se confirmó cambiando P1 de B a A y viendo `XX` pasar de `01` a `00`.

**Conclusión:** en modo memoria, iCUE solo ofrece botones del control. Cada acción es un registro fijo de 10 bytes con un solo valor, sin lugar para secuencias ni tiempos. No hay evidencia de que el firmware soporte macros guardadas. Probar otros tipos de acción implicaría escribir datos desconocidos en el control, y se descartó para no arriesgarlo.

Además, en modo software iCUE resuelve las asignaciones por software, igual que `scuf_macros.py`: lee la paleta en Col04 e inyecta por `ScufOneCtl0`.

## Estabilidad y varios controles

- **El control vuelve solo a modo hardware** (prop `0x03` = 1) tras un reset, reposo o suspensión del puerto USB. En modo 1 deja de reportar paletas en Col04 y rechaza escrituras con status `0x09`.
- **El keepalive `02 08 12` se acepta (status 0) aun en modo hardware**, así que no sirve para detectar la caída: hay que leer `0x03` (`02 08 02 03`) periódicamente. La app lo hace cada 2 s y re-sincroniza (modo 2 + `84`/`85`/`c0`).
- **Respuestas en Col03:** `01 00 <opcode> <status> <valor u32 LE>`; leer con un handle overlapped propio, descartando acks viejos antes de cada pedido.
- **Suspensión selectiva de USB** de Windows (plan de energía, `2a737441…\48e6b7a6…`) activada = causa principal de caídas.
- **Prueba de resistencia** (`--stress N`): forzar modo hardware + re-sincronizar + reabrir handles cada 10 rondas → 500/500 recuperadas; tras ~cientos de cambios de modo seguidos el control puede dejar de responder ~1 s y se recupera reabriendo.
- **Varios controles:** cada `\\.\ScufOneCtl<n>` (n = 0..4) devuelve en el IOCTL `0x22E848` el **serial USB** del control (UTF-16), igual al último segmento del device instance `USB\VID_2E95&PID_434D\<serial>`. Las colecciones HID de un mismo control comparten el prefijo de instancia (`9&21192933&0&000x`); el serial se obtiene subiendo dos padres en el árbol PnP (HID → interfaz MI_04 → dispositivo compuesto).
- **Receptor (probado):** PID `0x434E` con el control conectado por radio; cuando el control está enchufado por cable el receptor pasa a `0x5046`, sin interfaz `MI_03` ni `ScufOneCtl`. No tiene la colección de headset, así que los números se corren: comandos en `MI_04&Col02` y paletas en `MI_04&Col03`. Por eso la app elige por uso HID (página `0xFF42`, uso 1 = comandos, uso 2 = entrada), no por número de colección.
  - Byte de enlace `0x08` = el propio receptor (firmware 0.12.53), `0x09` = el control a través de él. Las respuestas del control llegan como `01 01 <opcode> …` en ~80 ms (por cable ~2 ms).
  - `\\.\ScufOneCtl<n>` devuelve el **serial USB del receptor**, no el del control. El reporte de paletas es igual que por cable.
  - **Mismo control por cable o receptor:** el archivo Bragi 5 (`PairingId`, 8 bytes) da lo mismo por cable (enlace `0x08`) y por receptor (`0x09`). La app lo guarda al ver el control por cable y, por receptor, usa el serial del control que tenga ese `PairingId`. Lectura de archivos: `0d <handle> <fileid u16>` abrir, `09 <handle>` tamaño (u16 en los bytes 6-7 de la respuesta), `08 <handle>` leer (datos desde el byte 4), `05 01 <handle>` cerrar; status `01` = archivo inexistente (el archivo `SerialNumber`, 31, no existe en este control).
- **Tira de luz:** el frame `02 08 06 00 1b 00 00 00` + 9R 9G 9B es una escritura al handle de archivo 0; sin abrirlo antes con `02 08 0d 00 01` (FileId 1, RealTimeRgbLightings) el control responde status `03` y no cambia el color. Con **modo eco** activo (prop `0x0b` = 1, se alterna con G5) la tira queda apagada aunque acepte el color (`re/rgb_probe.py`).

## Conflictos y trampas

- **iCUE** tiene que estar cerrado: también pone el modo software y pelea por el control.
- **PyInstaller `--onefile`** lanza un proceso padre (bootloader) y uno hijo. Si se mata solo el padre (`Stop-Process` por PID), el hijo queda corriendo oculto con las macros activas. Hay que matar todos los procesos por nombre y después restaurar el modo hardware (`python re\replay.py hardware`).
- **Cerrar la consola con la X** no restaura el modo hardware. Hay que salir con Ctrl+C.

## Cómo se averiguó

- **Frida sobre `iCUE.exe`** (`re/hook_svc2.js`): hooks de `NtCreateFile`, `NtWriteFile` y `NtDeviceIoControlFile` en ntdll. Así salieron el modo software en Col03 y la inyección por `ScufOneCtl0`. Se filtran los IOCTL `0x229354`/`0x225358`, que son CorsairLLAccess (RGB de RAM por SMBus).
- **El hook no cubría `NtReadFile`**, por eso nunca se vio cómo lee iCUE las paletas. Se resolvió leyendo Col03/Col04 directamente en modo software, sin iCUE (`re/probe_paddles.py`).
- **ZeroCue** (github.com/N7Steve/ZeroCue) hace otra cosa: reemplaza el driver por WinUSB, lee el USB crudo con libusb y expone un pad virtual con ViGEm. Eso agrega un salto y un segundo pad. Lista el PID `0x434D` como "wired V1 experimental". Su dato de que el byte 6 trae las G-keys se confirmó.

## Pendiente / no verificado

- **Receptor inalámbrico:** otro PID (ZeroCue: `0x434E`/`0x5046` para V1). No se sabe si `ScufOneCtl0` y Col04 funcionan igual.
- **¿Hace falta el IOCTL `0x22E848` antes de cada `WriteFile`?**
- **Timeout real del keepalive:** cuánto tarda el pad en volver a modo hardware si no se manda.

## Archivos

| Archivo | Qué hace |
|---|---|
| `scuf-rs/` | Aplicación actual (Rust) |
| `legacy/scuf_macros.py` | Primera versión: programa de macros. Lee `macros.json` (se recarga en caliente) y `botones.json` |
| `legacy/identificar_botones.py` | Asigna nombres a los botones extra y guarda `botones.json` |
| `legacy/macros.json` | `"P1": ["X:40", "A:40", "B:40"]`, combinaciones con `+`, `gap_ms` entre pasos |
| `re/` | Scripts de investigación (hooks de Frida, pruebas de lectura, inyección y mezcla) |
