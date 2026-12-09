# Verifies the vendored third-party binaries and project artwork in vendor\
# against the pinned SHA-256 table (docs/VENDOR.md).
# Exit code 0 = every file present and matching; 1 = missing or corrupted.
# A corrupted file must be restored from git: git checkout -- vendor
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$vendor = Join-Path $root 'vendor'
$pinned = [ordered]@{
    'smartctl.exe'       = '7a1d485c69c1d699e9b1bdbaa250749814d2c96166e252d8f6f005287426a4f8'
    'cygwin1.dll'        = '7a7b0e88109ad8e48fffd1f6d2649f98635c50c3305acd5e456e3ccd7e912078'
    'cygstdc++-6.dll'    = '0596a54463dc1995c004dbdb1a75676a46729ea17047d34c1b02aa2355474adc'
    'cygiconv-2.dll'     = 'ef60ac449ec718c1724bad21c9e0c9904659ada9644f3ac7ea8ad5d5b8d8140e'
    'cygintl-8.dll'      = 'f0a4bcb595d5bea1b3172c9df95de94d602c047eaac23d71d570b96ad70299a8'
    'cyggcc_s-seh-1.dll' = '2aa1cb02f63b828c7fdbf0c23e7cc7832047184913c7d81db5d5102caef0a4eb'
    'app.ico'            = '7e33ab4cc0e49620fbd04b34bb2049c351dae530347c9e31ad16b70531c3d18f'
    'icon.png'           = '83792ad6680f548f529013df5133761afde686abf447edd171d1fedc74fe2c50'
    'icon.rgba'          = '1d8670a8fc544df3a6619b5c6f3bade763d139c47728da0ef23da5e3bb543c49'
}
$bad = 0
foreach ($name in $pinned.Keys) {
    $p = Join-Path $vendor $name
    if (-not (Test-Path -LiteralPath $p)) {
        Write-Host "MISSING $name"
        $bad++
        continue
    }
    $h = (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLower()
    if ($h -ne $pinned[$name]) {
        Write-Host "BAD     $name"
        Write-Host "  pinned $($pinned[$name])"
        Write-Host "  actual $h"
        $bad++
    } else {
        Write-Host "ok      $name"
    }
}
if ($bad -gt 0) {
    Write-Host "VENDOR CHECK FAILED: $bad file(s) missing or corrupted."
    Write-Host "Restore them from git: git checkout -- vendor"
    Write-Host "Never run the tool with unverified third-party binaries."
    exit 1
}
Write-Host "VENDOR CHECK OK: all $($pinned.Count) files match the pinned SHA-256."
