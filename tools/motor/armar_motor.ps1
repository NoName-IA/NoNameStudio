# Arma el motor de separación con IA que va dentro de la app de PC (carpeta motor\ junto al .exe):
#   motor\python\  Python portátil 3.13 con audio-separator, torch (CPU), Basic Pitch, faster-whisper y transformers (letras y su alineador)
#   motor\modelos\ los modelos de Alta y Máxima (Mel-Band RoFormer, Demucs, Demucs afinado y de 6 pistas)
# Así otra PC no necesita instalar Python ni bajar nada.
# Uso: powershell -ExecutionPolicy Bypass -File tools\motor\armar_motor.ps1
$ErrorActionPreference = "Stop"
$raiz = (Resolve-Path "$PSScriptRoot\..\..").Path
$motor = "$raiz\motor"
$py = "$motor\python"
$ver = "3.13.15"
$sistema = "$env:LOCALAPPDATA\Programs\Python\Python313\python.exe"
$origenModelos = "$env:LOCALAPPDATA\NoName Studio\modelos"

New-Item -ItemType Directory -Force $py, "$motor\modelos" | Out-Null

# 1) Python portátil (embeddable) de python.org
if (-not (Test-Path "$py\python.exe")) {
    $zip = "$env:TEMP\python-$ver-embed-amd64.zip"
    Invoke-WebRequest "https://www.python.org/ftp/python/$ver/python-$ver-embed-amd64.zip" -OutFile $zip
    Expand-Archive $zip -DestinationPath $py -Force
}
# que lea sus paquetes de Lib\site-packages
$pth = Get-ChildItem "$py\python*._pth" | Select-Object -First 1
Set-Content -Encoding ascii $pth.FullName "python313.zip`r`n.`r`nLib\site-packages`r`nimport site"

# 2) Paquetes (con el pip del Python del sistema, misma versión)
$sp = "$py\Lib\site-packages"
New-Item -ItemType Directory -Force $sp | Out-Null
& $sistema -m pip install --disable-pip-version-check --no-warn-script-location --upgrade --target $sp "audio-separator[cpu]" audioread onnxruntime pretty_midi mir_eval resampy librosa scikit-learn soundfile faster-whisper transformers
if ($LASTEXITCODE -ne 0) { throw "pip falló" }
& $sistema -m pip install --disable-pip-version-check --no-warn-script-location --upgrade --no-deps --target $sp basic-pitch
if ($LASTEXITCODE -ne 0) { throw "pip (basic-pitch) falló" }

# 3) Modelos
$archivos = "vocals_mel_band_roformer.ckpt", "vocals_mel_band_roformer.yaml", "htdemucs.yaml", "htdemucs_ft.yaml", "htdemucs_6s.yaml", "download_checks.json",
    "955717e8-8726e21a.th", "04573f0d-f3cf25b2.th", "92cfc3b6-ef3bcb9c.th", "d12395a8-e57c48e6.th", "f7e0c4bc-ba3fe64a.th", "5c90dfd2-34c22ccb.th"
foreach ($a in $archivos) { Copy-Item "$origenModelos\$a" "$motor\modelos\" -Force }

# 4) Prueba: que cargue sin el Python del sistema
& "$py\python.exe" -s -c "import audio_separator.separator, basic_pitch, onnxruntime, torch, faster_whisper, transformers; print('motor listo, torch', torch.__version__)"
if ($LASTEXITCODE -ne 0) { throw "el motor no carga" }
"{0:N0} MB" -f ((Get-ChildItem $motor -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)
