# fetch_vendor.ps1 — obtain and VERIFY the vendored smartmontools binaries.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File scripts\fetch_vendor.ps1
#       verifies hashes of whatever already lies in ..\vendor
#   powershell -ExecutionPolicy Bypass -File scripts\fetch_vendor.ps1 -Url <official zip>
#       downloads the official smartmontools 7.4 Windows zip, extracts smartctl.exe and
#       the Cygwin DLLs into ..\vendor, then verifies.
#
# A file whose SHA-256 does not match the pinned value is NEVER left in vendor\:
# a substituted binary must not reach a disk-handling toolchain.

param(
    [string]$Url = ''
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$vendor = Join-Path $root 'vendor'
New-Item -ItemType Directory -Force -Path $vendor | Out-Null

$pinned = @{
    'smartctl.exe'       = '7a1d485c69c1d699e9b1bdbaa250749814d2c96166e252d8f6f005287426a4f8'
    'cygwin1.dll'        = '7a7b0e88109ad8e48fffd1f6d2649f98635c50c3305acd5e456e3ccd7e912078'
    'cygstdc++-6.dll'    = '0596a54463dc1995c004dbdb1a75676a46729ea17047d34c1b02aa2355474adc'
    'cygiconv-2.dll'     = 'ef60ac449ec718c1724bad21c9e0c9904659ada9644f3ac7ea8ad5d5b8d8140e'
    'cygintl-8.dll'      = 'f0a4bcb595d5bea1b3172c9df95de94d602c047eaac23d71d570b96ad70299a8'
    'cyggcc_s-seh-1.dll' = '2aa1cb02f63b828c7fdbf0c23e7cc7832047184913c7d81db5d5102caef0a4eb'
}

function Get-Sha256([string]$Path) {
    (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

if ($Url -ne '') {
    $tmp = Join-Path $env:TEMP ('smartmontools_' + [guid]::NewGuid().ToString('n') + '.zip')
    Write-Host "Downloading $Url"
    Invoke-WebRequest -Uri $Url -OutFile $tmp -UseBasicParsing
    $extract = Join-Path $env:TEMP ('smextract_' + [guid]::NewGuid().ToString('n'))
    Expand-Archive -LiteralPath $tmp -DestinationPath $extract -Force
    foreach ($name in $pinned.Keys) {
        $found = Get-ChildItem -Path $extract -Recurse -Filter $name | Select-Object -First 1
        if (-not $found) { Write-Host "NOT FOUND in zip: $name"; exit 1 }
        Copy-Item -LiteralPath $found.FullName -Destination (Join-Path $vendor $name) -Force
    }
    Remove-Item -LiteralPath $tmp -Force
    [System.IO.Directory]::Delete($extract, $true)
}

$fail = 0
foreach ($name in $pinned.Keys) {
    $p = Join-Path $vendor $name
    if (-not (Test-Path -LiteralPath $p)) {
        Write-Host "MISSING  $name (run with -Url to fetch)"
        $fail = 1
        continue
    }
    $h = Get-Sha256 $p
    if ($h -eq $pinned[$name]) {
        Write-Host "OK       $name  $h"
    } else {
        Write-Host "MISMATCH $name  got $h"
        Remove-Item -LiteralPath $p -Force
        Write-Host "         removed: a substituted binary must not stay in vendor\"
        $fail = 1
    }
}
if ($fail -eq 0) {
    Write-Host 'VENDOR OK: all pinned hashes match.'
} else {
    Write-Host 'VENDOR NOT READY: see messages above.'
    exit 1
}
