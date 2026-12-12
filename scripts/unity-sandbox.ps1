param(
    [ValidateSet("EditMode", "PlayMode", "All")]
    [string]$Test,
    [string]$UnityVersion = "2022.3.62f3"
)
$ErrorActionPreference = "Stop"
$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
Set-Location $root
$unity = Join-Path $env:ProgramFiles "Unity/Hub/Editor/$UnityVersion/Editor/Unity.exe"
if (!(Test-Path -LiteralPath $unity)) { throw "Unity $UnityVersion not found at $unity" }
$fontDirs = @(
    (Join-Path $env:WINDIR "Fonts"),
    (Join-Path $env:LOCALAPPDATA "Microsoft/Windows/Fonts")
)
$fontNames = @(
    "NotoSerifJP-Regular.ttf",
    "NotoSerifJP-SemiBold.ttf",
    "NotoSerifSC-Regular.ttf",
    "NotoSerifSC-SemiBold.ttf"
)
$fontSources = @{}
$missingFonts = foreach ($fontName in $fontNames) {
    foreach ($dir in $fontDirs) {
        $candidate = Join-Path $dir $fontName
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $fontSources[$fontName] = $candidate
            break
        }
    }
    if (!$fontSources.ContainsKey($fontName)) { $fontName }
}
if ($missingFonts) {
    throw "Install the missing Noto Serif TTFs and rerun: $($missingFonts -join ', '). Searched: $($fontDirs -join '; ')."
}
$project = Join-Path $root "unity/Sandbox"
$stage = Join-Path $root "artifacts/upm/com.ktory.unity"
$results = Join-Path $root "artifacts/unity"
New-Item -ItemType Directory -Force $results | Out-Null
& "$PSScriptRoot/publish-upm.ps1" -StageTo $stage
$package = Get-Content "$stage/package.json" -Raw | ConvertFrom-Json
$sampleRoot = Join-Path $project "Assets/Samples/Ktory for Unity"
# This project reserves its entire imported Ktory sample directory for generated copies.
# Remove previous versions as duplicate assembly names/scripts would otherwise compile.
if (Test-Path -LiteralPath $sampleRoot) {
    $resolved = (Resolve-Path -LiteralPath $sampleRoot).Path
    if ($resolved -ne [System.IO.Path]::GetFullPath($sampleRoot)) { throw "Unexpected sample path: $resolved" }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
$versionDir = Join-Path $sampleRoot $package.version
New-Item -ItemType Directory -Force $versionDir | Out-Null
# Package Manager imports a sample into <version>/<sample displayName>; mirror that path exactly.
$sample = $package.samples | Where-Object { $_.path -eq "Samples~/MinimalUI" }
$sampleDir = Join-Path $versionDir $sample.displayName
Copy-Item -LiteralPath "$stage/Samples~/MinimalUI" -Destination $sampleDir -Recurse
Copy-Item -LiteralPath "$stage/Samples~/MinimalUI.meta" -Destination "$sampleDir.meta"
$stageUI = $package.samples | Where-Object { $_.path -eq "Samples~/StageStandard" }
Copy-Item -LiteralPath "$stage/Samples~/StageStandard" -Destination (Join-Path $versionDir $stageUI.displayName) -Recurse
Copy-Item -LiteralPath "$stage/Samples~/StageStandard.meta" -Destination (Join-Path $versionDir "$($stageUI.displayName).meta")
$generated = Join-Path $project "Assets/ReaderSample/Generated"
New-Item -ItemType Directory -Force $generated | Out-Null
Copy-Item -LiteralPath "$root/samples/sample.ktr" -Destination "$generated/sample.ktr" -Force
Copy-Item -LiteralPath "$root/src/Ktory.Reader/wwwroot/audio/phosphorescence.mp3" -Destination "$generated/phosphorescence.mp3" -Force

# Generated copies stay local to the sandbox.
foreach ($fontName in $fontNames) {
    Copy-Item -LiteralPath $fontSources[$fontName] -Destination (Join-Path $generated $fontName) -Force
}
function Invoke-Unity([string]$name, [string[]]$options) {
    $log = Join-Path $results "$name.log"
    $arguments = @("-batchmode", "-projectPath", ('"' + $project + '"'), "-logFile", ('"' + $log + '"')) + $options
    Write-Host ">>> Unity $name (log: $log)"
    $process = Start-Process -FilePath $unity -ArgumentList $arguments -Wait -PassThru -WindowStyle Hidden
    if ($process.ExitCode -ne 0) { throw "Unity $name exited $($process.ExitCode). See $log" }
}
$modes = if ($Test -eq "All") { @("EditMode", "PlayMode") } elseif ($Test) { @($Test) } else { @() }
foreach ($mode in $modes) {
    $xml = Join-Path $results "$mode.xml"
    if (Test-Path -LiteralPath $xml) { Remove-Item -LiteralPath $xml -Force }
}
$buildMethod = if ($Test) { "ReaderSampleBuilder.BuildForTests" } else { "ReaderSampleBuilder.Build" }
Invoke-Unity "generate" @("-quit", "-executeMethod", $buildMethod)
if (!(Test-Path -LiteralPath "$generated/ReaderSample.unity") -or !(Select-String -LiteralPath "$results/generate.log" -SimpleMatch "Ktory ReaderSample generated and verified.")) { throw "ReaderSample scene was not generated and verified." }
if ($Test) {
    foreach ($mode in $modes) {
        $xml = Join-Path $results "$mode.xml"
        # Do not pass -quit with -runTests; the Unity Test Runner exits on completion.
        Invoke-Unity $mode @("-runTests", "-testPlatform", $mode, "-testResults", ('"' + $xml + '"'))
        if (!(Test-Path -LiteralPath $xml)) { throw "Unity $mode produced no test results." }
        [xml]$report = Get-Content -LiteralPath $xml -Raw
        $run = $report.'test-run'
        Write-Host ">>> $mode : $($run.passed) passed, $($run.failed) failed, $($run.total) total"
        if ($run.result -ne "Passed" -or [int]$run.total -eq 0 -or [int]$run.failed -ne 0) {
            throw "Unity $mode tests failed or were not discovered."
        }
    }
    # Leave the generated reader scene open, not the empty test bootstrap.
    Invoke-Unity "open-sample" @("-quit", "-executeMethod", "ReaderSampleBuilder.OpenSample")
}
Write-Host ">>> Open $project and load Assets/ReaderSample/Generated/ReaderSample.unity to play."

