# Requires a visible desktop. Use the same machine, display and power settings
# for comparisons. The script never signs into GroupMe.
param(
    [double] $BudgetMs = 25,
    [string] $TargetDir = '.\target',
    [switch] $SkipBuild
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if (-not $SkipBuild) {
        cargo build --locked --profile ui-bench --bin CrabMe --target-dir $TargetDir
        if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    }
    $violations = @()
    foreach ($scenario in 'sample','large') {
        $arguments = @('--bench-ui')
        if ($scenario -eq 'large') { $arguments += '--large' }
        $started = Get-Date
        $app = Start-Process -FilePath (Join-Path $TargetDir 'ui-bench\CrabMe.exe') -ArgumentList $arguments -Wait -PassThru
        $report = Get-Item -LiteralPath '.\target\ui-benchmark.csv'
        if ($app.ExitCode -ne 0 -or $report.LastWriteTime -lt $started) {
            throw "Benchmark failed to complete for $scenario."
        }
        $rows = Import-Csv -LiteralPath $report.FullName
        if ($rows.Count -ne 5) { throw 'Incomplete benchmark report.' }
        foreach ($row in $rows) {
            $p95 = [double]::Parse($row.p95_ms, [Globalization.CultureInfo]::InvariantCulture)
            Write-Output "$scenario $($row.action)  median $($row.median_ms) ms  p95 $p95 ms  max $($row.max_ms) ms"
            if ($p95 -gt $BudgetMs) { $violations += "$scenario $($row.action)" }
        }
    }
    if ($violations.Count) { throw "Exceeded the $BudgetMs ms p95 frame budget for $($violations -join ', ')." }
}
finally {
    Pop-Location
}
