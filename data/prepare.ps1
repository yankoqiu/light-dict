# Optional local data build. This script is never invoked by the application.
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$dir=Join-Path $root 'target/ecdict'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
function Get-DictionarySource([string]$Url,[string]$FileName,[string]$Digest) {
    $path=Join-Path $dir $FileName
    if (!(Test-Path -LiteralPath $path)) {
        & curl.exe -fLsS --retry 2 $Url -o $path
        if ($LASTEXITCODE -ne 0) { throw "Download failed for $FileName" }
    }
    if ($Digest -and (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $Digest) {
        throw "Unexpected digest for $FileName"
    }
}
$ec='https://raw.githubusercontent.com/skywind3000/ECDICT/39cfb9672c0906b63569e0453c2e6abfb9ab182a'
$ipa='https://raw.githubusercontent.com/open-dict-data/ipa-dict/972cd67dd5f96bc5660e28070cde26e3928abcd7'
Get-DictionarySource "$ec/LICENSE" LICENSE
Get-DictionarySource "$ipa/LICENSE" ipa-LICENSE
Get-DictionarySource "$ipa/README.md" ipa-README.md
Get-DictionarySource "$ec/ecdict.csv" ecdict.csv D1ECBDF9EE2B920AFB6F430CA6B6BB9F559588CF0DFF86E04BD255F9390843CC
Get-DictionarySource "$ipa/data/en_UK.txt" ipa-en_UK.txt 221394CAEF0CF723B4F2DF81A98AC33191293257B88AED5B1FB89466D3A0DC77
Get-DictionarySource "$ipa/data/en_US.txt" ipa-en_US.txt 2AF6F154A5C363275F052D1F85ACEDEF38ED185CA9745AA4314BE77F6B70DE67
& (Join-Path $root 'target/release/import.exe') "$dir/ecdict.csv" "$root/target/release/dict.sqlite" "$dir/ipa-en_UK.txt" "$dir/ipa-en_US.txt"
if ($LASTEXITCODE -ne 0) { throw 'Import failed' }
