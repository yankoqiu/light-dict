$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$dir=Join-Path $root 'target/bench'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$exe=Join-Path $dir 'light-dict.exe'
Copy-Item -LiteralPath (Join-Path $root 'target/release/light-dict.exe') -Destination $exe
$p=Start-Process -FilePath $exe -ArgumentList '--bench-idle' -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 60
$p.Refresh()
if ($p.HasExited) { throw 'Benchmark process exited during warm-up.' }
$cpu=$p.TotalProcessorTime.TotalSeconds
$timer=[Diagnostics.Stopwatch]::StartNew()
$observations=foreach ($i in 1..300) {
    $delay=[int]($i*1000-$timer.ElapsedMilliseconds)
    if ($delay -gt 0) { Start-Sleep -Milliseconds $delay }
    $obs=Get-CimInstance -ClassName Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)"
    if (!$obs) { throw 'Private working set counter unavailable.' }
    [pscustomobject]@{Second=$i;Bytes=$obs.WorkingSetPrivate}
}
$p.Refresh()
$cpuMean=($p.TotalProcessorTime.TotalSeconds-$cpu)/$timer.Elapsed.TotalSeconds/[Environment]::ProcessorCount*100
$observations | Export-Csv -NoTypeInformation -Path (Join-Path $dir 'idle.csv')
$peak=($observations | Measure-Object -Property Bytes -Maximum).Maximum/1MB
Write-Output "Tray only | Private WS peak $peak MiB | CPU $cpuMean % | samples $($observations.Count)"
$p.WaitForExit(20000) | Out-Null
