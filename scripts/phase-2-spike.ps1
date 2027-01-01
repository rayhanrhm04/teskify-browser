param(
    [string]$OutputFile = (Join-Path (Split-Path -Parent $PSScriptRoot) 'docs/evidence/phase-2-spike.json'),
    [switch]$Responsive,
    [switch]$WorkspaceBenchmark
)

$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
$binary = Join-Path $project 'src-tauri/target/debug/teskify-phase2-spike.exe'
if (-not (Test-Path -LiteralPath $binary)) { throw 'Build the Phase 2 spike binary first.' }
$root = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ('teskify-phase2-' + [guid]::NewGuid()))
$fixture = $null
$app = $null
$names = 'TESKIFY_PHASE2_SPIKE_DIR','WEBVIEW2_USER_DATA_FOLDER','TESKIFY_PHASE0_SMOKE','TESKIFY_PHASE1_SMOKE','TESKIFY_BENCHMARK_DIR','TESKIFY_RESPONSIVE_SPIKE'
$old = @{}
foreach ($name in $names) { $old[$name] = [Environment]::GetEnvironmentVariable($name) }
try {
    $env:TESKIFY_PHASE2_SPIKE_DIR = $root.FullName
    $env:WEBVIEW2_USER_DATA_FOLDER = (New-Item -ItemType Directory -Path (Join-Path $root.FullName 'webview')).FullName
    $env:TESKIFY_PHASE0_SMOKE = $null
    $env:TESKIFY_PHASE1_SMOKE = $null
    $env:TESKIFY_BENCHMARK_DIR = $null
    $env:TESKIFY_RESPONSIVE_SPIKE = if ($WorkspaceBenchmark) { 'benchmark' } elseif ($Responsive) { '1' } else { $null }
    $fixtureScript = Join-Path $PSScriptRoot 'phase-2-fixture.mjs'
    $fixture = Start-Process node -ArgumentList ('"' + $fixtureScript + '"') -WindowStyle Hidden -PassThru
    $ready = $false
    for ($i = 0; $i -lt 20; $i++) {
        if ($fixture.HasExited) { throw 'The isolated fixture could not bind ports 4319 and 4320.' }
        try { $ready = (Invoke-WebRequest 'http://127.0.0.1:4319/counts' -TimeoutSec 1).StatusCode -eq 200 } catch {}
        if ($ready) { break }
        Start-Sleep -Milliseconds 200
    }
    if (!$ready -or $fixture.HasExited) { throw 'The fixture did not become ready.' }
    $diagnostics = Join-Path $root.FullName 'stderr.txt'
    $app = Start-Process -FilePath $binary -WindowStyle Hidden -RedirectStandardError $diagnostics -PassThru
    $finished = $app.WaitForExit(180000)
    $report = Join-Path $root.FullName 'report.json'
    if (!$finished -or $app.ExitCode -ne 0 -or !(Test-Path -LiteralPath $report)) {
        if (Test-Path -LiteralPath $diagnostics) { Get-Content -LiteralPath $diagnostics -Tail 30 }
        if (Test-Path -LiteralPath $report) { Get-Content -LiteralPath $report -Raw }
        throw "Spike did not complete cleanly (exited=$finished, code=$($app.ExitCode))."
    }
    $raw = Get-Content -LiteralPath $report -Raw
    $result = ConvertFrom-Json -InputObject $raw
    Set-Content -LiteralPath $OutputFile -Value $raw -Encoding utf8
    $raw
    if (!$result.completed) { throw 'The Phase 2 spike did not finish collecting evidence.' }
} finally {
    foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name,$old[$name]) }
    if ($app -and !$app.HasExited) { [void]$app.CloseMainWindow(); if (!$app.WaitForExit(5000)) { $app.Kill() } }
    if ($fixture -and !$fixture.HasExited) { $fixture.Kill() }
    $target = (Resolve-Path -LiteralPath $root.FullName).Path
    if ((Split-Path -Parent $target) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and (Split-Path -Leaf $target) -like 'teskify-phase2-*') {
        for ($attempt = 0; $attempt -lt 12 -and (Test-Path -LiteralPath $target); $attempt++) {
            Remove-Item -LiteralPath $target -Recurse -Force -ErrorAction SilentlyContinue
            if (Test-Path -LiteralPath $target) { Start-Sleep -Milliseconds 250 }
        }
    }
}
