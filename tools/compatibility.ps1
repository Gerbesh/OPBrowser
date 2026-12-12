param(
    [string]$Test262Path = "",
    [string]$WptPath = "",
    [string]$OutputDir = "artifacts/compatibility",
    [switch]$ExternalOnly,
    [switch]$RuntimeOnly
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path $PSScriptRoot -Parent
$Cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $Cargo)) {
    $Cargo = (Get-Command cargo -ErrorAction Stop).Source
}

if ([System.IO.Path]::IsPathRooted($OutputDir)) {
    $ResolvedOutput = $OutputDir
} else {
    $ResolvedOutput = Join-Path $RepoRoot $OutputDir
}
New-Item -ItemType Directory -Path $ResolvedOutput -Force | Out-Null

function Invoke-CargoCheck {
    param([string]$Name, [string[]]$Arguments)
    Write-Host ""
    Write-Host "== $Name =="
    & $Cargo @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Name failed with exit code $LASTEXITCODE"
    }
}

function Read-Test262Report {
    param([string]$Path, [string]$Manifest, [string]$Revision)

    $Suite = [System.IO.Path]::GetFileNameWithoutExtension($Manifest)
    $Lines = Get-Content -LiteralPath $Manifest -Encoding utf8
    $Files = @($Lines | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith("#") })
    # These are the pinned sample sizes and phase counts, independent of what
    # the probe managed to read. A new sample needs a new, explicit baseline.
    $Counts = @{ schema_version = 1; skipped_modules = 0 }
    switch -CaseSensitive ($Suite) {
        "test262-parser-v1" {
            $Counts += @{ passed = 2000; total = 2000; positive = 1639; negative_parse = 361; modules = 25 }
        }
        "test262-runtime-v1" {
            $Counts += @{ passed = 91; positive_passed = 91; runtime_negative_passed = 0; parse_negative_passed = 0 }
        }
        "test262-runtime-v2" {
            $Counts += @{ passed = 289; positive_passed = 263; runtime_negative_passed = 1; parse_negative_passed = 25 }
        }
        default { throw "Unknown Test262 suite $Suite" }
    }
    if ($Lines -cnotcontains "# upstream=$Revision" -or $Lines -cnotcontains "# entries=$($Counts.passed)" -or
        $Files.Count -ne $Counts.passed) {
        throw "$Suite manifest does not match the pinned revision and sample size"
    }

    $Json = Get-Content -LiteralPath $Path -Raw -Encoding utf8
    $Report = ConvertFrom-Json -InputObject $Json
    if (-not $Json.TrimStart().StartsWith("{") -or $Report.suite -isnot [string] -or $Report.suite -cne $Suite -or
        $Report.upstream -isnot [string] -or $Report.upstream -cne $Revision) {
        throw "$Suite report has an invalid suite or revision in $Path"
    }
    $Runtime = $Suite -ne "test262-parser-v1"
    if ($Runtime) {
        if ($Report.revision_verified -isnot [bool] -or -not $Report.revision_verified) {
            throw "$Suite did not verify its Test262 checkout"
        }
        $Counts += @{
            listed = $Files.Count; attempted = $Files.Count; failed = 0; skipped = 0
            skipped_async = 0; skipped_strict = 0; skipped_parse_negative = 0
            skipped_includes = 0; skipped_other = 0
        }
    }
    foreach ($Field in $Counts.Keys) {
        $Value = $Report.$Field
        if (($Value -isnot [long] -and $Value -isnot [int]) -or $Value -ne $Counts[$Field]) {
            throw "$Suite expected $Field=$($Counts[$Field]), got '$Value' in $Path"
        }
    }
    if (($Report.percent -isnot [double] -and $Report.percent -isnot [long] -and $Report.percent -isnot [int]) -or
        $Report.percent -ne 100) {
        throw "$Suite expected percent=100 in $Path"
    }
    if ($Runtime) {
        if ($Report.cases -isnot [array] -or $Report.cases.Count -ne $Files.Count) {
            throw "$Suite requires exactly $($Files.Count) case results"
        }
        for ($Index = 0; $Index -lt $Files.Count; $Index++) {
            $Case = $Report.cases[$Index]
            if ($Case.file -isnot [string] -or $Case.file -cne $Files[$Index] -or
                $Case.status -isnot [string] -or $Case.status -cne "pass" -or
                $Case.detail -isnot [string] -or $Case.detail.Length -ne 0) {
                throw "$Suite expected a passing case for $($Files[$Index]) at index $Index in $Path"
            }
        }
    }
    return $Report
}

function Invoke-Test262Probe {
    param([string]$Binary, [string]$Manifest, [string]$Path)

    # A previous successful JSON file must never count as a new measurement.
    $Fresh = "$Path.$([guid]::NewGuid().ToString('N')).tmp"
    & $Cargo run -p op_js --quiet --bin $Binary -- $ResolvedTest262 --manifest $Manifest --json-out $Fresh | Out-Host
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $Fresh -PathType Leaf)) {
        throw "$Binary failed to produce a fresh report for $Manifest (exit code $LASTEXITCODE)"
    }
    Move-Item -LiteralPath $Fresh -Destination $Path -Force
    Read-Test262Report -Path $Path -Manifest $Manifest -Revision $Test262Revision
}

function Write-ShieldsBadge {
    param(
        [string]$Path,
        [string]$Label,
        [double]$Percent,
        [int]$Passed,
        [int]$Total
    )
    $Badge = @{
        schemaVersion = 1
        label = $Label
        message = ("{0:N2}% ({1}/{2})" -f $Percent, $Passed, $Total)
        color = "informational"
    } | ConvertTo-Json -Compress
    Set-Content -Path $Path -Value $Badge -Encoding utf8
}

Write-Host "OPBrowser compatibility measurement"
Write-Host "Project-owned regressions and external conformance subsets are reported separately."

Push-Location $RepoRoot
try {
    if (-not $ExternalOnly) {
        Invoke-CargoCheck "HTML project tests" @("test", "-p", "op_html", "--quiet")
        Invoke-CargoCheck "CSS project tests" @("test", "-p", "op_css", "--quiet")
        Invoke-CargoCheck "Layout project tests" @("test", "-p", "op_layout", "--quiet")
        Invoke-CargoCheck "Engine integration tests" @("test", "-p", "op_engine", "--quiet")
        Invoke-CargoCheck "JavaScript project tests" @("test", "-p", "op_js", "--quiet")
    }

    $Summary = @("# OPBrowser compatibility", "")

    if ($Test262Path) {
        $ResolvedTest262 = (Resolve-Path -LiteralPath $Test262Path).Path
        $Checkout = Split-Path -Parent $ResolvedTest262
        $Test262Revision = (Get-Content (Join-Path $RepoRoot "compat\upstream.env") -Raw | ConvertFrom-StringData).TEST262_REVISION
        $ActualRevision = & git -C $Checkout rev-parse HEAD
        if ($LASTEXITCODE -ne 0 -or $Test262Revision -cnotmatch '^[0-9a-f]{40}$' -or $ActualRevision -cne $Test262Revision) {
            throw "Test262 checkout must match compat/upstream.env ($Test262Revision)"
        }
        foreach ($Helper in "sta.js", "assert.js") {
            if (-not (Test-Path -LiteralPath (Join-Path $Checkout "harness\$Helper") -PathType Leaf)) {
                throw "Missing Test262 harness/$Helper next to $ResolvedTest262"
            }
        }
        if (-not $RuntimeOnly) {
            $Test262Manifest = Join-Path $RepoRoot "compat\test262-parser-v1.txt"
            $Test262Json = Join-Path $ResolvedOutput "test262-parser-v1.json"
            Write-Host ""
            Write-Host "== Test262 parser subset v1 =="
            $Metric = Invoke-Test262Probe "test262_probe" $Test262Manifest $Test262Json
            Write-ShieldsBadge -Path (Join-Path $ResolvedOutput "test262-parser-v1-badge.json") -Label "Test262 parser v1" -Percent $Metric.percent -Passed $Metric.passed -Total $Metric.total
            $Summary += ("- Test262 parser v1: **{0:N2}%** ({1}/{2}), upstream {3}" -f $Metric.percent, $Metric.passed, $Metric.total, $Metric.upstream)
        } else {
            $Summary += "- Test262 parser v1: not run (RuntimeOnly)"
        }

        $RuntimeManifest = Join-Path $RepoRoot "compat\test262-runtime-v1.txt"
        $RuntimeJson = Join-Path $ResolvedOutput "test262-runtime-v1.json"
        Write-Host ""
        Write-Host "== Test262 runtime classic-script subset v1 =="
        $RuntimeMetric = Invoke-Test262Probe "test262_runtime_probe" $RuntimeManifest $RuntimeJson
        Write-ShieldsBadge -Path (Join-Path $ResolvedOutput "test262-runtime-v1-badge.json") -Label "Test262 runtime v1" -Percent $RuntimeMetric.percent -Passed $RuntimeMetric.passed -Total $RuntimeMetric.attempted
        $Summary += ("- Test262 runtime v1: **{0:N2}%** ({1}/{2} attempted); {3} explicitly skipped; pinned revision verified={4}. Narrow classic-script sample only." -f $RuntimeMetric.percent, $RuntimeMetric.passed, $RuntimeMetric.attempted, $RuntimeMetric.skipped, $RuntimeMetric.revision_verified)

        $RuntimeV2Manifest = Join-Path $RepoRoot "compat\test262-runtime-v2.txt"
        $RuntimeV2Json = Join-Path $ResolvedOutput "test262-runtime-v2.json"
        Write-Host ""
        Write-Host "== Test262 runtime broader sample v2 =="
        $RuntimeV2Metric = Invoke-Test262Probe "test262_runtime_probe" $RuntimeV2Manifest $RuntimeV2Json
        Write-ShieldsBadge -Path (Join-Path $ResolvedOutput "test262-runtime-v2-badge.json") -Label "Test262 runtime v2" -Percent $RuntimeV2Metric.percent -Passed $RuntimeV2Metric.passed -Total $RuntimeV2Metric.attempted
        $Summary += ("- Test262 runtime v2: **{0:N2}%** ({1}/{2} attempted); {3} explicitly skipped among {4} listed in 25 families; pinned revision verified={5}. Not full ECMAScript coverage." -f $RuntimeV2Metric.percent, $RuntimeV2Metric.passed, $RuntimeV2Metric.attempted, $RuntimeV2Metric.skipped, $RuntimeV2Metric.listed, $RuntimeV2Metric.revision_verified)
    } else {
        Write-Host ""
        Write-Host "Test262 parser and runtime subsets skipped. Pass -Test262Path <path-to-test262-test>."
        $Summary += "- Test262 parser v1: not run"
        $Summary += "- Test262 runtime v1: not run"
        $Summary += "- Test262 runtime v2: not run"
    }

    if ($WptPath) {
        $ResolvedWpt = (Resolve-Path $WptPath).Path
        $WptManifest = Join-Path $RepoRoot "compat\wpt-static-v1.tsv"
        $WptJson = Join-Path $ResolvedOutput "wpt-static-v1.json"
        Write-Host ""
        Write-Host "== WPT static reftest subset v1 =="
        & $Cargo run -p op_browser --quiet --bin wpt_probe -- $ResolvedWpt $WptManifest --json-out $WptJson
        if ($LASTEXITCODE -ne 0) {
            throw "WPT static subset failed with exit code $LASTEXITCODE"
        }
        $Metric = Get-Content $WptJson -Raw | ConvertFrom-Json
        Write-ShieldsBadge -Path (Join-Path $ResolvedOutput "wpt-static-v1-badge.json") -Label "WPT static v1" -Percent $Metric.percent -Passed $Metric.passed -Total $Metric.total
        $Summary += ("- WPT static v1: **{0:N2}%** ({1}/{2}), upstream {3}" -f $Metric.percent, $Metric.passed, $Metric.total, $Metric.upstream)

        $WptPositioningManifest = Join-Path $RepoRoot "compat\wpt-positioning-v1.tsv"
        $WptPositioningJson = Join-Path $ResolvedOutput "wpt-positioning-v1.json"
        Write-Host ""
        Write-Host "== WPT positioning/visual-formatting subset v1 =="
        & $Cargo run -p op_browser --quiet --bin wpt_probe -- $ResolvedWpt $WptPositioningManifest --json-out $WptPositioningJson
        if ($LASTEXITCODE -ne 0) {
            throw "WPT positioning subset failed with exit code $LASTEXITCODE"
        }
        $PositioningMetric = Get-Content $WptPositioningJson -Raw | ConvertFrom-Json
        Write-ShieldsBadge -Path (Join-Path $ResolvedOutput "wpt-positioning-v1-badge.json") -Label "WPT positioning v1" -Percent $PositioningMetric.percent -Passed $PositioningMetric.passed -Total $PositioningMetric.total
        $Summary += ("- WPT positioning v1: **{0:N2}%** ({1}/{2}), upstream {3}" -f $PositioningMetric.percent, $PositioningMetric.passed, $PositioningMetric.total, $PositioningMetric.upstream)
    } else {
        Write-Host ""
        Write-Host "WPT static subset skipped. Pass -WptPath <path-to-wpt-checkout>."
        $Summary += "- WPT static v1: not run"
    }

    $Summary += ""
    $Summary += "These percentages describe only the named, versioned subsets. They are not full WPT or full ECMAScript conformance scores."
    Set-Content -Path (Join-Path $ResolvedOutput "summary.md") -Value $Summary -Encoding utf8

    Write-Host ""
    Write-Host "Compatibility artifacts: $ResolvedOutput"
} finally {
    Pop-Location
}
