param([string]$Publisher = 'CN=LightDict Development')
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$sdk = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe' | Sort-Object FullName -Descending | Select-Object -First 1
if (!$sdk) { throw 'Install the Windows SDK with MakeAppx first.' }
$stage = Join-Path $root ('target/msix-' + [Guid]::NewGuid().ToString('N'))
$assets = Join-Path $stage 'Assets'
New-Item -Type Directory -Path $assets -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'target/release/light-dict.exe') -Destination $stage
Copy-Item -LiteralPath (Join-Path $root 'assets/providers/LICENSE.txt') -Destination (Join-Path $assets 'Provider-Icons-LICENSE.txt')
foreach ($name in @('LICENSE.txt', 'NOTICE.txt')) {
    Copy-Item -LiteralPath (Join-Path $root "assets/ocr/$name") -Destination (Join-Path $assets "OCR-$name")
}
[xml]$manifest = Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot 'AppxManifest.xml')
$manifest.Package.Identity.Publisher = $Publisher
$manifest.Save((Join-Path $stage 'AppxManifest.xml'))
foreach ($name in @('Store.png', 'Small.png', 'Large.png')) {
    Copy-Item -LiteralPath (Join-Path $root "assets/$name") -Destination $assets
}
& $sdk.FullName pack /o /d $stage /p (Join-Path $root 'target/LightDict-unsigned.msix')
if ($LASTEXITCODE -ne 0) { throw 'MakeAppx validation failed' }
