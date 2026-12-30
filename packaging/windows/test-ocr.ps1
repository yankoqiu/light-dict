# Offline Windows OCR integration check. Only a synthetic bitmap is transmitted.
param([string]$Executable = "$PSScriptRoot/../../target/release/light-dict.exe", [string]$FirstWord='hello')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$bitmap = [System.Drawing.Bitmap]::new(540,112,[System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$font = [System.Drawing.Font]::new('Arial',36)
$start = [Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Executable).Path,'--ocr-worker')
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$child = [Diagnostics.Process]::Start($start)
try {
    $writer = [IO.BinaryWriter]::new($child.StandardInput.BaseStream)
    $reader = [IO.BinaryReader]::new($child.StandardOutput.BaseStream)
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
        $rect = [Drawing.Rectangle]::new(0,0,540,112)
        $lock = $bitmap.LockBits($rect,[Drawing.Imaging.ImageLockMode]::ReadOnly,$bitmap.PixelFormat)
        $pixels = [byte[]]::new(540*112*4)
        [Runtime.InteropServices.Marshal]::Copy($lock.Scan0,$pixels,0,$pixels.Length)
        $bitmap.UnlockBits($lock)
        foreach ($n in @($test,540,112,2160,1)) { $writer.Write([UInt64]$n) }
        $writer.Write($pixels)
        $writer.Flush()
        $len = $reader.ReadUInt32()
        if ($len -eq 0 -or $len -gt 4194304) { throw 'Check the Windows OCR language pack and package identity.' }
        $reply = [Text.Encoding]::UTF8.GetString($reader.ReadBytes($len)) | ConvertFrom-Json
        if ($reply.id -ne $test -or $reply.words[0].text -ne $FirstWord -or $reply.words[1].text -ne 'world') {
            Write-Output ($reply | ConvertTo-Json -Depth 4)
            throw 'Unexpected OCR text or reply ID.'
        }
        Write-Output "Sample $test passed"
    }
} finally {
    $child.StandardInput.Close()
    $child.Dispose()
    $font.Dispose()
    $graphics.Dispose()
    $bitmap.Dispose()
}
