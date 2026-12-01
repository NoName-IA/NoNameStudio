# Arma el instalador de PC: NoNameStudio.exe (release) + motor de separación (Python portátil y modelos).
# Resultado: instalador\salida\NoNameStudio-Setup-<versión>.exe (~1,5–2 GB; los modelos casi no se comprimen).
# Si la carpeta motor\ no existe, primero corre tools\motor\armar_motor.ps1.
# Uso: powershell -ExecutionPolicy Bypass -File tools\instalador\armar_instalador.ps1
$ErrorActionPreference = "Stop"
$raiz = (Resolve-Path "$PSScriptRoot\..\..").Path
Set-Location $raiz
$env:PATH = "$env:LOCALAPPDATA\Programs\winlibs\mingw64\bin;$env:PATH"
if (-not (Test-Path "$raiz\motor\python\python.exe")) {
    & powershell -NoProfile -ExecutionPolicy Bypass -File "$raiz\tools\motor\armar_motor.ps1"
    if ($LASTEXITCODE -ne 0) { throw "No se pudo armar el motor." }
}
$env:NN_VERSION = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
cmd /c "cargo build --release > %TEMP%\nns_release.log 2>&1"
if ($LASTEXITCODE -ne 0) { throw "No compiló (mira %TEMP%\nns_release.log)." }
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" /Q "$PSScriptRoot\noname_studio.iss"
if ($LASTEXITCODE -ne 0) { throw "No se pudo compilar el instalador." }
Get-ChildItem "$raiz\instalador\salida" | Format-Table Name, @{n="MB";e={[int]($_.Length/1MB)}}
