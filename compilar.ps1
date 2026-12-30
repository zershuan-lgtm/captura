# Compila Captura y deja el resultado en dist\. Si Captura está abierta, ciérrala y ábrela para usar la nueva.
$ErrorActionPreference = 'Stop'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:USERPROFILE\.winlibs\mingw64\bin;$env:PATH"
# Ruta corta: el enlazador falla si la carpeta del proyecto es muy profunda
$env:CARGO_TARGET_DIR = "$env:TEMP\captura-target"
Set-Location $PSScriptRoot
cargo build --release
if ($LASTEXITCODE) { exit $LASTEXITCODE }
New-Item -ItemType Directory -Force dist | Out-Null
# Un .exe abierto no se puede sobrescribir, pero sí renombrar
Remove-Item dist\captura.anterior -Force -ErrorAction SilentlyContinue
if (Test-Path dist\captura.exe) { Move-Item dist\captura.exe dist\captura.anterior -Force }
Copy-Item "$env:CARGO_TARGET_DIR\release\captura.exe" dist\
Write-Host "Listo: $PSScriptRoot\dist\captura.exe"
