# Build the FFI fixture in a version-specific copy of the complete Sandbox.
param(
    [ValidateSet("Editor", "iOS", "WebGL")]
    [string]$Target = "Editor",
    [ValidatePattern('^\d+\.\d+\.\d+[abfp]\d+$')]
    [string]$UnityVersion = "6000.6.9f1",
    [string]$UnityExecutable
)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot/..").Path
$isWin = $env:OS -eq "Windows_NT"
if (!$UnityExecutable) {
    $UnityExecutable = if ($isWin) { "$env:ProgramFiles/Unity/Hub/Editor/$UnityVersion/Editor/Unity.exe" }
        else { "/Applications/Unity/Hub/Editor/$UnityVersion/Unity.app/Contents/MacOS/Unity" }
}
$unity = (Resolve-Path -LiteralPath $UnityExecutable).Path
$out = "$root/artifacts/unity-native/$UnityVersion/$Target"
$project = "$out/Sandbox"
$package = "$project/Packages/com.ktory.unity"
$source = "$root/unity/Sandbox"
New-Item -ItemType Directory -Force "$project/Packages" | Out-Null
if (!(Test-Path "$project/ProjectSettings")) {
    Copy-Item "$source/ProjectSettings" $project -Recurse
}
Copy-Item "$source/Assets" $project -Recurse -Force
& "$PSScriptRoot/publish-upm.ps1" -StageTo $package

$manifest = Get-Content "$source/Packages/manifest.json" -Raw | ConvertFrom-Json
$manifest.dependencies.'com.ktory.unity' = "file:com.ktory.unity"
if ($UnityVersion.StartsWith("6000.")) {
    $builtin = if ($isWin) { "$(Split-Path $unity)/Data/Resources/PackageManager/BuiltInPackages" }
        else { "$(Split-Path $unity)/../Resources/PackageManager/BuiltInPackages" }
    foreach ($name in @("com.unity.test-framework", "com.unity.timeline", "com.unity.ugui", "com.unity.textmeshpro")) {
        $manifest.dependencies.$name = (Get-Content "$builtin/$name/package.json" -Raw | ConvertFrom-Json).version
    }
}
$manifest | ConvertTo-Json -Depth 10 | Set-Content "$project/Packages/manifest.json" -Encoding utf8
$info = Get-Content "$package/package.json" -Raw | ConvertFrom-Json
# This is a generated Sandbox. Older sample versions define the same assembly.
$sampleRoot = Join-Path $project "Assets/Samples/Ktory for Unity"
if (Test-Path -LiteralPath $sampleRoot) { Remove-Item -LiteralPath $sampleRoot -Recurse -Force }
foreach ($sample in $info.samples | Where-Object { $_.path -in @("Samples~/MinimalUI", "Samples~/StageStandard") }) {
    $samplePath = "$sampleRoot/$($info.version)/$($sample.displayName)"
    New-Item -ItemType Directory -Force $samplePath | Out-Null
    Copy-Item "$package/$($sample.path)/*" $samplePath -Recurse -Force
}

$log = "$out/unity.log"
$argsUnity = @("-batchmode", "-nographics", "-quit", "-accept-apiupdate", "-projectPath", "`"$project`"", "-logFile", "`"$log`"")
if ($Target -eq "Editor") {
    $argsUnity += @("-executeMethod", "KtoryNativeSmokeBuild.CheckEditor")
} else {
    $argsUnity += @("-buildTarget", $Target, "-executeMethod", "KtoryNativeSmokeBuild.Build")
}
$env:KTORY_SMOKE_OUTPUT = "$out/Player"
Write-Host ">>> $UnityVersion $Target ($log)"
$process = Start-Process -FilePath $unity -ArgumentList $argsUnity -Wait -PassThru
if ($process.ExitCode -ne 0) { throw "Unity exited $($process.ExitCode). See $log" }
if ($Target -eq "Editor") {
    if (!(Select-String -LiteralPath $log -SimpleMatch "KTORY_NATIVE_SMOKE_OK")) { throw "No Rust smoke marker in $log" }
    Select-String -LiteralPath $log -Pattern "Ktory Rust |KTORY_NATIVE_SMOKE_OK"
} else {
    Write-Host ">>> Player build at $env:KTORY_SMOKE_OUTPUT"
}
