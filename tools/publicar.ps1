# Publica una versión en GitHub (Releases de NoName-IA/NoNameStudio) para que la app se actualice sola.
# Antes: subir la versión en Cargo.toml, escribir su sección en NOVEDADES.md, armar con tools\armar.ps1 y hacer push.
# Sube dist\NoNameStudio.exe y dist\NoNameStudio.apk (y el instalador completo si pasas -ConInstalador).
# Uso: powershell -ExecutionPolicy Bypass -File tools\publicar.ps1   (o con -Notas "texto" para no usar NOVEDADES.md)
param([string]$Notas = "", [switch]$ConInstalador)
$ErrorActionPreference = "Stop"
$raiz = (Resolve-Path "$PSScriptRoot\..").Path
Set-Location $raiz
$repo = "NoName-IA/NoNameStudio"
$ver = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
# sin -Notas: el texto de esta versión en NOVEDADES.md (lo mismo que muestra la ventana «Novedades»)
if (-not $Notas) {
    $lineas = Get-Content NOVEDADES.md -Encoding UTF8
    $ini = [Array]::IndexOf($lineas, "## $ver")
    if ($ini -lt 0) { throw "NOVEDADES.md no tiene la sección ## $ver" }
    $fin = $ini + 1
    while ($fin -lt $lineas.Count -and -not $lineas[$fin].StartsWith("## ")) { $fin++ }
    $Notas = (($lineas[($ini + 1)..($fin - 1)]) -join "`n").Trim()
}
# la credencial de GitHub que ya usa git (no se guarda en ningún archivo)
$cred = "protocol=https`nhost=github.com`n`n" | git credential fill
$token = ($cred | Where-Object { $_ -like "password=*" }) -replace "^password=", ""
if (-not $token) { throw "No hay credencial de GitHub en git." }
$h = @{ Authorization = "Bearer $token"; Accept = "application/vnd.github+json"; "User-Agent" = "NoNameStudio-publicar" }
$cuerpo = @{ tag_name = "v$ver"; name = "NoName Studio $ver"; body = $Notas; target_commitish = "main" } | ConvertTo-Json
$rel = Invoke-RestMethod -Method Post -Uri "https://api.github.com/repos/$repo/releases" -Headers $h -Body ([Text.Encoding]::UTF8.GetBytes($cuerpo)) -ContentType "application/json; charset=utf-8"
$archivos = @("dist\NoNameStudio.exe", "dist\NoNameStudio.apk")
if ($ConInstalador) { $archivos += (Get-ChildItem "instalador\salida\NoNameStudio-Setup-$ver.exe").FullName }
foreach ($a in $archivos) {
    $n = Split-Path $a -Leaf
    "Subiendo $n…"
    Invoke-RestMethod -Method Post -Uri "https://uploads.github.com/repos/$repo/releases/$($rel.id)/assets?name=$n" -Headers $h -InFile $a -ContentType "application/octet-stream" -TimeoutSec 3600 | Out-Null
}
"Publicada: $($rel.html_url)"
