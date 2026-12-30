param([string]$Publisher = 'CN=LightDict Development')
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$sdk = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe' | Sort-Object FullName -Descending | Select-Object -First 1
if (!$sdk) { throw 'Install the Windows SDK with MakeAppx first.' }
$stage = Join-Path $root ('target/msix-' + [Guid]::NewGuid().ToString('N'))
$assets = Join-Path $stage 'Assets'
New-Item -Type Directory -Path $assets -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'target/release/light-dict.exe') -Destination $stage
[xml]$manifest = Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot 'AppxManifest.xml')
$manifest.Package.Identity.Publisher = $Publisher
$manifest.Save((Join-Path $stage 'AppxManifest.xml'))
Add-Type -AssemblyName System.Drawing
foreach ($pair in @(@('Store',50),@('Small',44),@('Large',150))) {
    $n = $pair[1]
    $b = [System.Drawing.Bitmap]::new($n,$n)
    $g = [System.Drawing.Graphics]::FromImage($b)
    try {
        $g.Clear([System.Drawing.Color]::FromArgb(18,102,218))
        foreach ($x in @(0.18,0.53)) {
            $g.FillRectangle([System.Drawing.Brushes]::White,[float]($x*$n),[float]($n*0.23),[float]($n*0.29),[float]($n*0.54))
        }
        $b.Save((Join-Path $assets ($pair[0]+'.png')),[System.Drawing.Imaging.ImageFormat]::Png)
    } finally { $g.Dispose(); $b.Dispose() }
}
& $sdk.FullName pack /o /d $stage /p (Join-Path $root 'target/LightDict-unsigned.msix')
if ($LASTEXITCODE -ne 0) { throw 'MakeAppx validation failed' }
