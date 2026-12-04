# Instala SCUF ENVISION PRO v2 para el usuario actual (sin permisos de administrador).
# Uso: clic derecho -> Ejecutar con PowerShell, o:  powershell -ExecutionPolicy Bypass -File instalar.ps1
$ErrorActionPreference = 'Stop'
$src = Join-Path $PSScriptRoot 'SCUF ENVISION PRO v2.exe'
if (-not (Test-Path $src)) { throw "No se encontró '$src' junto a este script." }

$dest = Join-Path $env:LOCALAPPDATA 'Programs\SCUF ENVISION PRO v2'
New-Item -ItemType Directory -Force $dest | Out-Null
Get-Process 'SCUF ENVISION PRO v2' -ErrorAction SilentlyContinue | Stop-Process -Force
Copy-Item $src $dest -Force
$exe = Join-Path $dest 'SCUF ENVISION PRO v2.exe'

$ws = New-Object -ComObject WScript.Shell
foreach ($dir in @([Environment]::GetFolderPath('Desktop'), (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'))) {
    $lnk = $ws.CreateShortcut((Join-Path $dir 'SCUF ENVISION PRO v2.lnk'))
    $lnk.TargetPath = $exe
    $lnk.WorkingDirectory = $dest
    $lnk.IconLocation = "$exe,0"
    $lnk.Save()
}

# Evita que Windows suspenda el puerto USB del control (causa de caídas a modo hardware).
$sub = '2a737441-1930-4402-8d77-b2bebba308a3'; $set = '48e6b7a6-50f5-4782-a5d4-53bb8f07e226'
powercfg /setacvalueindex SCHEME_CURRENT $sub $set 0
powercfg /setdcvalueindex SCHEME_CURRENT $sub $set 0
powercfg /setactive SCHEME_CURRENT

Write-Host "Instalado en $dest (accesos directos en el escritorio y el menú Inicio)."
Write-Host "Suspensión selectiva de USB desactivada."
Write-Host "Recordá: los drivers de SCUF tienen que estar instalados (iCUE una vez) y iCUE cerrado."
