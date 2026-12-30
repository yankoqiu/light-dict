# Offline Windows OCR integration check. Only a synthetic bitmap is transmitted.
param(
    [string]$Executable = "$PSScriptRoot/../../target/release/light-dict.exe",
    [string]$FirstWord = 'hello',
    [switch]$Regions
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function Read-Sample($Bitmap, $Writer, $Reader, $Id, $Pick) {
    $width = $Bitmap.Width
    $height = $Bitmap.Height
    $rect = [Drawing.Rectangle]::new(0,0,$width,$height)
    $lock = $Bitmap.LockBits($rect,[Drawing.Imaging.ImageLockMode]::ReadOnly,$Bitmap.PixelFormat)
    try {
        $pixels = [byte[]]::new($width*$height*4)
        [Runtime.InteropServices.Marshal]::Copy($lock.Scan0,$pixels,0,$pixels.Length)
    } finally {
        $Bitmap.UnlockBits($lock)
    }
    foreach ($n in @($Id,$width,$height,($width*4),$Pick)) { $Writer.Write([UInt64]$n) }
    $Writer.Write($pixels)
    $Writer.Flush()
    $len = $Reader.ReadUInt32()
    if ($len -eq 0 -or $len -gt 4194304) { throw 'Check the Windows OCR language pack and package identity.' }
    $reply = [Text.Encoding]::UTF8.GetString($Reader.ReadBytes($len)) | ConvertFrom-Json
    if ($reply.id -ne $Id) { throw 'Unexpected OCR reply ID.' }
    return $reply
}

$start = [Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Executable).Path,'--ocr-worker')
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$child = [Diagnostics.Process]::Start($start)
try {
    $writer = [IO.BinaryWriter]::new($child.StandardInput.BaseStream)
    $reader = [IO.BinaryReader]::new($child.StandardOutput.BaseStream)
    if ($Regions) {
        $cases = Get-Content -Encoding UTF8 -Raw "$PSScriptRoot/../../tests/fixtures/ocr-regions.json" | ConvertFrom-Json
        $hits = 0
        $id = 0
        foreach ($case in $cases) {
            $id++
            $bitmap = [Drawing.Bitmap]::new($case.width,$case.height,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
            $graphics = [Drawing.Graphics]::FromImage($bitmap)
            $family = if ($case.font) { $case.font } else { 'Microsoft YaHei UI' }
            $font = [Drawing.Font]::new($family,$case.size,[Drawing.FontStyle]::Regular,[Drawing.GraphicsUnit]::Pixel)
            try {
                if ($case.dark) {
                    $graphics.Clear([Drawing.Color]::FromArgb(24,30,40))
                    $brush = [Drawing.Brushes]::White
                } else {
                    $graphics.Clear([Drawing.Color]::White)
                    $brush = [Drawing.Brushes]::Black
                }
                $graphics.TextRenderingHint = [Drawing.Text.TextRenderingHint]::AntiAliasGridFit
                $graphics.DrawString($case.text,$font,$brush,1.0,0.0)
                $graphics.Flush()
                $reply = Read-Sample $bitmap $writer $reader $id 0
                if ($case.text -ceq $reply.text) {
                    $hits++
                } else {
                    Write-Output "Sample $id ($family, $($case.size) px) expected '$($case.text)', got '$($reply.text)'"
                }
            } finally {
                $font.Dispose()
                $graphics.Dispose()
                $bitmap.Dispose()
            }
        }
        Write-Output "Exact region matches $hits / $id"
        return
    }
    $bitmap = [Drawing.Bitmap]::new(540,112,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $font = [Drawing.Font]::new('Arial',36)
    foreach ($test in 1,2) {
        if ($test -eq 1) {
            $graphics.Clear([Drawing.Color]::White)
            $brush = [Drawing.Brushes]::Black
        } else {
            $graphics.Clear([Drawing.Color]::Black)
            $brush = [Drawing.Brushes]::White
        }
        $graphics.DrawString("$FirstWord world",$font,$brush,20,22)
        $graphics.Flush()
        $reply = Read-Sample $bitmap $writer $reader $test 1
        if ($reply.words[0].text -ne $FirstWord -or $reply.words[1].text -ne 'world') {
            Write-Output ($reply | ConvertTo-Json -Depth 4)
            throw 'Unexpected OCR text or reply ID.'
        }
        Write-Output "Sample $test passed"
    }
} finally {
    $child.StandardInput.Close()
    $child.Dispose()
    if (!$Regions) {
        $font.Dispose()
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}
