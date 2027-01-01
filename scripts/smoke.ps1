param([int]$TimeoutSeconds = 90, [ValidateSet('zero','write','read','productivity','private','responsive','capture','inspector')] [string]$Phase = 'zero', [string]$Binary)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$project = Split-Path -Parent $PSScriptRoot
$binary = if ($Binary) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Binary) } else { Join-Path $project 'src-tauri/target/debug/teskify.exe' }
$reportName = switch ($Phase) {
    'zero' { 'phase-0-smoke.json' }
    'productivity' { 'phase-1-5-productivity.json' }
    'private' { 'phase-1-5-private.json' }
    'responsive' { 'phase-2f-responsive.json' }
    'capture' { 'phase-2i-capture.json' }
    'inspector' { 'phase-2j-inspector.json' }
    default { "phase-1-$Phase.json" }
}
$report = Join-Path (Join-Path $env:LOCALAPPDATA 'com.teskify.browser') $reportName
if (-not (Test-Path -LiteralPath $binary)) {
    throw "Build the executable first. Expected $binary"
}

$fixture = $null
$app = $null
$originalSmoke = $env:TESKIFY_PHASE0_SMOKE
$originalBrowserSmoke = $env:TESKIFY_PHASE1_SMOKE
$previousWebviewData = $env:WEBVIEW2_USER_DATA_FOLDER
$previousArtifactData = $env:TESKIFY_TEST_EXPORT_DIR
$testDir = $null

function Test-ReportExport($folder, [long]$reportId) {
    $name = "BUG-$reportId"
    $jsonPath = Join-Path $folder "$name.json"
    $markdown = Get-Content -LiteralPath (Join-Path $folder "$name.md") -Raw
    $jsonText = Get-Content -LiteralPath $jsonPath -Raw
    $export = $jsonText | ConvertFrom-Json
    if ($export.reportKey -ne $name -or $export.evidence.Count -ne 3 -or $jsonText.Contains('fixture-hidden')) { return $false }
    if ($markdown -notmatch '(?m)^    <script>fixture</script>\r?$') { return $false }
    $linkedImage = [regex]::Match($markdown, '\]\((teskify-screenshot-[A-Za-z0-9]+\.png)\)')
    if (-not $linkedImage.Success) { return $false }
    $imageBytes = [IO.File]::ReadAllBytes((Join-Path $folder $linkedImage.Groups[1].Value))
    if ([Convert]::ToBase64String($imageBytes) -ne $export.attachments[0].base64) { return $false }
    $zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $folder "$name.xlsx"))
    try {
        if (-not $zip.GetEntry('xl/workbook.xml') -or -not ($zip.Entries | Where-Object FullName -like 'xl/media/*.png')) { return $false }
        $strings = [IO.StreamReader]::new($zip.GetEntry('xl/sharedStrings.xml').Open())
        try {
            if (-not $strings.ReadToEnd().Contains('=2+3')) { return $false }
        } finally { $strings.Dispose() }
        foreach ($entry in $zip.Entries | Where-Object FullName -like 'xl/worksheets/sheet*.xml') {
            $reader = [IO.StreamReader]::new($entry.Open())
            try {
                if ($reader.ReadToEnd() -match '<f[\s/>]') { return $false }
            } finally { $reader.Dispose() }
        }
    } finally { $zip.Dispose() }
    return $true
}

function Test-BulkReportExport($folder) {
    $name = Join-Path $folder 'teskify-bug-reports'
    $jsonText = Get-Content -LiteralPath "$name.json" -Raw
    $reports = ($jsonText | ConvertFrom-Json).reports
    $titles = @('Fixture QA issue', 'Fixture with QA evidence')
    if ($reports.Count -ne 2 -or ($titles | Where-Object { $_ -cnotin $reports.fields.title }) -or
        $jsonText.Contains('Work-only report') -or $jsonText.Contains('fixture-hidden')) { return $false }
    $markdown = Get-Content -LiteralPath "$name.md" -Raw
    if (([regex]::Matches($markdown, '(?m)^## BUG-\d+').Count -ne 2) -or
        ($titles | Where-Object { -not $markdown.Contains($_) }) -or $markdown.Contains('Work-only report')) { return $false }
    $zip = [IO.Compression.ZipFile]::OpenRead("$name.xlsx")
    try {
        $strings = [IO.StreamReader]::new($zip.GetEntry('xl/sharedStrings.xml').Open())
        try { $values = $strings.ReadToEnd() } finally { $strings.Dispose() }
        if (($titles | Where-Object { -not $values.Contains($_) }) -or
            $values.Contains('Work-only report') -or -not $values.Contains('=2+3') -or
            -not $values.Contains('Occurrences: 5')) { return $false }
        $sheet = [IO.StreamReader]::new($zip.GetEntry('xl/worksheets/sheet1.xml').Open())
        try { $rows = $sheet.ReadToEnd() } finally { $sheet.Dispose() }
        return ([regex]::Matches($rows, '<row\s').Count -eq 3) -and $rows -notmatch '<f[\s/>]'
    } finally { $zip.Dispose() }
}

function Test-OfflineReportBundle($folder, [long]$reportId) {
    $zip = Join-Path $folder 'teskify-bug-reports.zip'
    $relocated = Join-Path $folder 'relocated report bundle'
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $relocated)
    $html = Get-Content -LiteralPath (Join-Path $relocated 'index.html') -Raw
    if (([regex]::Matches($html, '<section id="bug-\d+"').Count -ne 2) -or
        -not $html.Contains('Fixture QA issue') -or -not $html.Contains('Fixture with QA evidence') -or
        -not $html.Contains('&lt;script&gt;fixture&lt;/script&gt;') -or $html.Contains('<script>') -or
        $html.Contains('fixture-hidden') -or $html.Contains('Work-only report') -or
        $html -match '(href|src)="https?://') { return $false }
    $image = [regex]::Match($html, 'src="(attachments/bug-' + $reportId + '-\d+\.png)"')
    if (-not $image.Success) { return $false }
    $bytes = [IO.File]::ReadAllBytes((Join-Path $relocated $image.Groups[1].Value))
    $report = Get-Content -LiteralPath (Join-Path $folder "BUG-$reportId.json") -Raw | ConvertFrom-Json
    return [Convert]::ToBase64String($bytes) -eq $report.attachments[0].base64
}

try {
    $fixtureScript = Join-Path $PSScriptRoot $(if ($Phase -eq 'responsive') { 'phase-2-fixture.mjs' } else { 'fixture.mjs' })
    $fixture = Start-Process node -ArgumentList ('"' + $fixtureScript + '"') -WindowStyle Hidden -PassThru
    $ready = $false
    for ($attempt = 0; $attempt -lt 20; $attempt++) {
        if ($fixture.HasExited) { throw 'Fixture exited. Check whether port 4317 is occupied.' }
        try {
            $fixtureUrl = if ($Phase -eq 'responsive') { 'http://127.0.0.1:4319/counts' } else { 'http://127.0.0.1:4317/sample?tab=A' }
            $response = Invoke-WebRequest $fixtureUrl -TimeoutSec 1
            if ($response.StatusCode -eq 200 -and ($Phase -eq 'responsive' -or $response.Content -eq 'A')) {
                $ready = $true
                break
            }
        } catch {}
        Start-Sleep -Milliseconds 300
    }
    if (-not $ready -or $fixture.HasExited) { throw 'Fixture failed readiness check.' }

    if ($Phase -eq 'zero') {
        $env:TESKIFY_PHASE0_SMOKE = '1'
        $env:TESKIFY_PHASE1_SMOKE = $null
    } else {
        $env:TESKIFY_PHASE0_SMOKE = $null
        $env:TESKIFY_PHASE1_SMOKE = $Phase
    }
    if ($Phase -in 'zero','productivity','private','responsive','capture','inspector') {
        $testDir = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ('teskify-smoke-' + [guid]::NewGuid()))
        $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $testDir.FullName 'webview'
        $env:TESKIFY_TEST_EXPORT_DIR = $testDir.FullName
        @'
<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><DT><A HREF="https://example.com/">Smoke &amp; Unicode é</A><DT><A HREF="javascript:ignored">Unsafe</A></DL>
'@ | Set-Content -LiteralPath (Join-Path $testDir.FullName 'import.html') -Encoding utf8
        @'
url,title,visited_at
https://example.com/page,Fixture visit,2025-01-01T09:30:00Z
'@ | Set-Content -LiteralPath (Join-Path $testDir.FullName 'import.csv') -Encoding utf8
    }
    $started = [DateTime]::UtcNow
    $app = if ($Phase -eq 'private') { Start-Process $binary -ArgumentList '--private-window' -WindowStyle Hidden -PassThru } else { Start-Process $binary -WindowStyle Hidden -PassThru }
    while (([DateTime]::UtcNow - $started).TotalSeconds -lt $TimeoutSeconds) {
        if ($app.HasExited) { throw "Teskify exited with code $($app.ExitCode) before writing evidence." }
        $item = Get-Item -LiteralPath $report -ErrorAction SilentlyContinue
        if ($item -and $item.LastWriteTimeUtc -ge $started) {
            try {
                $content = Get-Content -LiteralPath $report -Raw
                $evidence = ConvertFrom-Json -InputObject $content
            } catch { continue }
            if ($null -ne $evidence.passed) {
                if ($Phase -eq 'productivity' -and $evidence.passed -and $evidence.exportFixtureReportId) {
                    $filesValid = Test-ReportExport $testDir.FullName $evidence.exportFixtureReportId
                    $bulkFilesValid = Test-BulkReportExport $testDir.FullName
                    $offlineBundleValid = Test-OfflineReportBundle $testDir.FullName $evidence.exportFixtureReportId
                    $htmlPreviewValid = $false
                    if ($evidence.openedReportHtml -and (Test-Path -LiteralPath $evidence.openedReportHtml)) {
                        $relocated = Join-Path $testDir.FullName 'relocated report bundle/index.html'
                        $htmlPreviewValid = (Get-FileHash -LiteralPath $evidence.openedReportHtml).Hash -eq (Get-FileHash -LiteralPath $relocated).Hash
                        $evidence.PSObject.Properties.Remove('openedReportHtml')
                    }
                    $evidence | Add-Member -NotePropertyName reportExportFilesVerified -NotePropertyValue $filesValid
                    $evidence | Add-Member -NotePropertyName bulkReportExportFilesVerified -NotePropertyValue $bulkFilesValid
                    $evidence | Add-Member -NotePropertyName offlineHtmlBundleVerified -NotePropertyValue $offlineBundleValid
                    $evidence | Add-Member -NotePropertyName openReportHtmlVerified -NotePropertyValue $htmlPreviewValid
                    $evidence.passed = $filesValid -and $bulkFilesValid -and $offlineBundleValid -and $htmlPreviewValid
                    $content = $evidence | ConvertTo-Json -Depth 12
                    Set-Content -LiteralPath $report -Value $content -Encoding utf8
                }
                $content
                if (-not $evidence.passed) { throw "Smoke check failed. Read $report." }
                return
            }
        }
        Start-Sleep -Milliseconds 300
    }
    throw "No fresh smoke evidence after $TimeoutSeconds seconds."
} finally {
    $env:TESKIFY_PHASE0_SMOKE = $originalSmoke
    $env:TESKIFY_PHASE1_SMOKE = $originalBrowserSmoke
    $env:WEBVIEW2_USER_DATA_FOLDER = $previousWebviewData
    $env:TESKIFY_TEST_EXPORT_DIR = $previousArtifactData
    if ($app -and -not $app.HasExited) {
        [void]$app.CloseMainWindow()
        if (-not $app.WaitForExit(5000)) { $app.Kill() }
    }
    if ($fixture -and -not $fixture.HasExited) { $fixture.Kill() }
    if ($testDir) {
        $expectedParent = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
        $resolved = (Resolve-Path -LiteralPath $testDir.FullName -ErrorAction SilentlyContinue).Path
        if ($resolved -and (Split-Path -Parent $resolved) -eq $expectedParent -and (Split-Path -Leaf $resolved) -like 'teskify-smoke-*') {
            Remove-Item -LiteralPath $resolved -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}
