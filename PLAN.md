# Plan de mejoras

## Fase 1 ✅ — Cero caídas
1. Reconexión rápida al enchufar (búsqueda cada 250 ms mientras no hay control).
2. Keepalive con confirmación (ack) cada 2 s: si el control lo rechaza o no responde, re-sincroniza o reconecta.
3. Comandos con respuesta: cada comando espera su ack y detecta rechazos (status `0x09` = modo hardware).
4. Vigilante: si el motor falla se reinicia solo; al cerrarse por cualquier vía el control vuelve a modo hardware.
5. Diagnóstico visible en Ajustes (re-sincronizaciones, reconexiones, últimas líneas de `eventos.log`).
6. Prueba de resistencia `--stress N` (caídas forzadas y reapertura de handles).

## Fase 2 ✅ — Varios controles
Solo el modelo del usuario (`2E95:434D`, tiene 3). Motor por dispositivo (`ScufOneCtl0..4`, emparejado por serial), configuración por serial, selector de control en la UI. Receptor inalámbrico (`434E`/`5046`, byte de enlace `0x09`): se agrega, a probar en la PC donde juega con receptor.

## Fase 3 ✅ — Interfaz
Asistente de primer uso, timeline con zoom/selección/deshacer, curvas de 5 puntos, notificaciones de Windows, pulido general.

## Fase 4 ✅ — Funciones
Cambio de perfil desde el control con color por perfil, cierre automático con juegos protegidos, paletas a teclado/mouse, prueba de drift y latencia.

## Fase 5 ✅ — Distribución
Instalador, backups de configuración, documentación y más tests.

Fuera de alcance: firmware, emparejado del receptor, activación de perfiles onboard (sin documentar, riesgo de brickeo).

## Estado (2026-12-04)
- Fase 1: hecha y probada (500/500 en `--stress`, caída forzada → re-sincroniza en < 2 s).
- Fase 2: hecha; probada con 1 control por cable y por receptor (el mismo control se reconoce por su `PairingId`). Pendiente probar 3 controles a la vez.
- Fase 3: deshacer/rehacer (Ctrl+Z/Ctrl+Y), revisión del sistema con "Arreglar", confirmación al eliminar, batería en la bandeja y aviso de batería baja. Curvas de 5 puntos descartadas (formato incompleto, riesgo).
- Fase 4: cambio de perfil con S1+S2, color por perfil, acción "Tecla / mouse", medición de drift, cerrar con juego protegido.
- Fase 5: copias diarias de la configuración, `instalar.ps1`, documentación.
