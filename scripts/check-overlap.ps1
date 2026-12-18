# Compare committed tips. Does not change refs, the index or the working tree.
[CmdletBinding()]
param(
    [string] $Candidate = 'HEAD',
    [string] $Base = 'origin/main',
    [string[]] $Pending = @()
)
$ErrorActionPreference = 'Stop'

function Resolve-CommitId([string] $Ref) {
    $commit = git rev-parse --verify --end-of-options "$Ref^{commit}"
    if ($LASTEXITCODE -ne 0) { throw "Fetch or correct the missing ref $Ref." }
    return $commit
}

$tip = Resolve-CommitId $Candidate
$main = Resolve-CommitId $Base
$changes = @(git diff --name-only "$main...$tip")
if ($LASTEXITCODE -ne 0) { throw "Cannot compare $Candidate with $Base." }

$conflicts = @()
foreach ($ref in (@($Base) + $Pending | Select-Object -Unique)) {
    $other = Resolve-CommitId $ref
    if ($tip -eq $other) { continue }
    if ($ref -ne $Base) {
        $paths = git diff --name-only "$main...$other"
        if ($LASTEXITCODE -ne 0) { throw "Cannot compare $ref with $Base." }
        $shared = @($paths | Where-Object { $changes -ccontains $_ })
        if ($shared) { Write-Output "$ref shares $($shared -join ', ')" }
    }
    $merge = @(git merge-tree --write-tree --name-only --no-messages $tip $other)
    if ($LASTEXITCODE -eq 1) {
        $conflicts += $ref
        Write-Output "$ref conflicts in $(($merge | Select-Object -Skip 1) -join ', ')"
    } elseif ($LASTEXITCODE -ne 0) {
        throw "Could not simulate merging $ref. Check git merge-tree support."
    } else {
        Write-Output "$ref merges cleanly with $Candidate."
    }
}
if ($conflicts) { throw "Resolve or sequence overlapping work for $($conflicts -join ', ')." }
