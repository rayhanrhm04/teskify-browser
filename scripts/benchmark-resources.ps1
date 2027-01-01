param(
    [string]$OutputFile = (Join-Path (Split-Path -Parent $PSScriptRoot) 'docs/evidence/teskify-phase-1-resources.json'),
    [int]$TimeoutSeconds = 190,
    [string]$Binary
)

$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
$binary = if ($Binary) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Binary) } else { Join-Path $project 'src-tauri/target/debug/teskify.exe' }
if (-not (Test-Path -LiteralPath $binary)) { throw "Build Teskify first. Expected $binary" }

$runDir = Join-Path $env:TEMP ('teskify-resources-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $runDir | Out-Null
$checkpoint = Join-Path $runDir 'checkpoint.json'
$resultFile = Join-Path $runDir 'result.json'
$ack = Join-Path $runDir 'ack'
$samples = [Collections.Generic.List[object]]::new()
$known = @{}
$fixture = $null
$app = $null
$previous = @{}
$variables = @('TESKIFY_BENCHMARK_DIR','WEBVIEW2_USER_DATA_FOLDER','TESKIFY_PHASE0_SMOKE','TESKIFY_PHASE1_SMOKE')
foreach ($name in $variables) { $previous[$name] = [Environment]::GetEnvironmentVariable($name) }

function Read-Json($path) {
    if (-not (Test-Path -LiteralPath $path)) { return $null }
    try { return Get-Content -LiteralPath $path -Raw | ConvertFrom-Json }
    catch { return $null }
}

function Get-ProcessSamples([int[]]$processIds) {
    $byId = @{}
    foreach ($process in (Get-Process -Id $processIds -ErrorAction SilentlyContinue)) {
        try {
            if ($process.HasExited) { continue }
            $identity = $process.StartTime.ToUniversalTime().Ticks
            $byId[$process.Id] = @{
                identity = $identity
                cpu = $process.TotalProcessorTime.TotalSeconds
                private = $process.PrivateMemorySize64
                resident = $process.WorkingSet64
            }
            $known[$process.Id] = $identity
        } catch { continue }
    }
    return $byId
}

try {
    $fixtureScript = Join-Path $PSScriptRoot 'fixture.mjs'
    $fixture = Start-Process node -ArgumentList ('"' + $fixtureScript + '"') -WindowStyle Hidden -PassThru
    $ready = $false
    for ($attempt = 0; $attempt -lt 30; $attempt++) {
        if ($fixture.HasExited) { throw 'Fixture exited. Check TCP port 4317.' }
        try {
            $response = Invoke-WebRequest 'http://127.0.0.1:4317/sample?tab=A' -TimeoutSec 1
            if ($response.Content -eq 'A') { $ready = $true; break }
        } catch {}
        Start-Sleep -Milliseconds 200
    }
    if (-not $ready -or $fixture.HasExited) { throw 'Benchmark fixture did not start.' }

    $env:TESKIFY_BENCHMARK_DIR = $runDir
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $runDir 'webview'
    $env:TESKIFY_PHASE0_SMOKE = $null
    $env:TESKIFY_PHASE1_SMOKE = $null
    $app = Start-Process $binary -WindowStyle Hidden -PassThru
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $lastMarker = ''
    $logical = [Environment]::ProcessorCount
    $completed = $null
    while ($timer.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        $app.Refresh()
        if ($app.HasExited) { throw "Teskify exited before producing a benchmark result ($($app.ExitCode))." }
        $completed = Read-Json $resultFile
        if ($null -ne $completed -and $null -ne $completed.passed) { break }
        $stage = Read-Json $checkpoint
        if ($null -eq $stage -or $stage.marker -eq $lastMarker) {
            Start-Sleep -Milliseconds 100
            continue
        }
        [int[]]$processIds = @($app.Id) + @($stage.pids) | Sort-Object -Unique
        $start = Get-ProcessSamples $processIds
        $startTime = $timer.Elapsed.TotalSeconds
        Start-Sleep -Milliseconds 1250
        $finish = Get-ProcessSamples $processIds
        $seconds = $timer.Elapsed.TotalSeconds - $startTime
        if (-not $finish.ContainsKey($app.Id) -or $finish.Count -lt 2) { throw 'Application and WebView2 processes were not both sampled.' }
        $cpuSeconds = 0.0
        foreach ($id in $finish.Keys) {
            if ($start.ContainsKey($id) -and $start[$id].identity -eq $finish[$id].identity) {
                $cpuSeconds += [Math]::Max(0.0, $finish[$id].cpu - $start[$id].cpu)
            }
        }
        $samples.Add([pscustomobject]@{
            stage = $stage.stage
            cycle = $stage.cycle
            activeViews = $stage.activeViews
            processes = $finish.Count
            privateMiB = [Math]::Round(($finish.Values.private | Measure-Object -Sum).Sum / 1MB, 2)
            workingSetMiB = [Math]::Round(($finish.Values.resident | Measure-Object -Sum).Sum / 1MB, 2)
            cpuPercent = [Math]::Round(100 * $cpuSeconds / ($seconds * $logical), 3)
            cpuCorePercent = [Math]::Round(100 * $cpuSeconds / $seconds, 2)
            elapsedSampleSeconds = [Math]::Round($seconds, 3)
        })
        Write-Host ("{0}, cycle {1}: {2:N1} MiB private, {3:N2}% CPU" -f $stage.stage,$stage.cycle,$samples[-1].privateMiB,$samples[-1].cpuPercent)
        $lastMarker = $stage.marker
        Set-Content -LiteralPath $ack -Value $lastMarker
    }

    if ($null -eq $completed -or $null -eq $completed.passed) { throw "Resource workload timed out. Check $runDir." }
    Set-Content -LiteralPath $ack -Value 'shutdown'
    $gracefulExit = $app.WaitForExit(12000) -and $app.ExitCode -eq 0
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do {
        $remaining = @(
            foreach ($id in $known.Keys) {
                $process = Get-Process -Id $id -ErrorAction SilentlyContinue
                if ($process) {
                    try { if ($process.StartTime.ToUniversalTime().Ticks -eq $known[$id]) { $id } } catch {}
                }
            }
        )
        if ($remaining.Count -gt 0) { Start-Sleep -Milliseconds 300 }
    } while ($remaining.Count -gt 0 -and [DateTime]::UtcNow -lt $deadline)

    $settled = @($samples | Where-Object { $_.stage -eq 'settled' -and $_.cycle -ge 1 })
    $tolerance = $null
    $drift = $null
    $peakSettledDrift = $null
    if ($settled.Count -gt 1) {
        $tolerance = [Math]::Round([Math]::Max(64.0, $settled[0].privateMiB * .20), 2)
        $drift = [Math]::Round($settled[-1].privateMiB - $settled[0].privateMiB, 2)
        $peakSettledDrift = [Math]::Round(($settled.privateMiB | Measure-Object -Maximum).Maximum - $settled[0].privateMiB, 2)
    }
    $layoutPassed = @($samples | Where-Object {
        ($_.stage -in 'settled','idle' -and $_.activeViews -ne 0) -or
        ($_.stage -eq 'five-tabs' -and $_.activeViews -ne 5) -or
        ($_.stage -eq 'one-tab' -and $_.activeViews -ne 1)
    }).Count -eq 0
    $cpuObserved = @($samples | Where-Object { $_.stage -eq 'five-tabs' -and $_.cpuPercent -gt 0 }).Count -gt 0
    $passes = [bool]($completed.passed -and $completed.closed -eq 45 -and $completed.destroyed -eq 45 -and
        $settled.Count -eq 8 -and $layoutPassed -and $peakSettledDrift -le $tolerance -and $cpuObserved -and
        $gracefulExit -and $remaining.Count -eq 0)
    [ordered]@{
        passed = $passes
        windows = [Environment]::OSVersion.Version.ToString()
        logicalProcessors = $logical
        binary = 'Windows debug build'
        criteria = '45 clean closes; zero open views at idle and settled checkpoints; settled private bytes within max(64 MiB, 20%) of first warmed cycle; measurable CPU under load; all sampled processes exit gracefully'
        closeChecks = $completed
        privateDriftMiB = $drift
        peakSettledDriftMiB = $peakSettledDrift
        allowedPrivateDriftMiB = $tolerance
        gracefulExit = $gracefulExit
        remainingProcessIds = $remaining
        samples = $samples
    } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $OutputFile -Encoding utf8
    if (-not $passes) { throw "Benchmark gates did not pass. See $OutputFile." }
    Write-Host "Benchmark passed. Evidence saved to $OutputFile."
} finally {
    foreach ($name in $variables) { [Environment]::SetEnvironmentVariable($name, $previous[$name]) }
    if ($app -and -not $app.HasExited) {
        [void]$app.CloseMainWindow()
        if (-not $app.WaitForExit(5000)) { $app.Kill() }
    }
    if ($fixture -and -not $fixture.HasExited) { $fixture.Kill() }
}
