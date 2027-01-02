<#
.SYNOPSIS
    Packages Ktory for Unity Package Manager (UPM) and updates the 'upm' branch with generated .meta files.
.DESCRIPTION
    Generates package .meta files from their paths. Bundles the Rust native plugins and managed API into the com.ktory.unity
    package on the 'upm' branch so Unity developers only need a single dependency:
    "com.ktory.unity": "https://github.com/Kutinana/Ktory.git#upm"
.PARAMETER Push
    If specified, automatically pushes the upm branch to origin.
.PARAMETER StageTo
    Writes the generated package to this directory instead of updating the upm branch (used by the Unity sandbox).
#>
param(
    [switch]$Push,
    [switch]$RequireAllPlatforms,
    [string]$StageTo,
    [string]$BranchName = "upm",
    [string]$RemoteName = "origin"
)

$ErrorActionPreference = "Stop"

$repoRoot = (git rev-parse --show-toplevel).Trim()
Set-Location $repoRoot

function Invoke-PackageGit {
    & git @args
    if ($LASTEXITCODE -ne 0) { throw "Git package operation failed (exit $LASTEXITCODE)." }
}

function Get-DeterministicGuid([string]$relPath) {
    # Normalize slashes to forward slashes for cross-platform deterministic hashing
    $normalized = $relPath.Replace("\", "/").ToLowerInvariant()
    $md5 = [System.Security.Cryptography.MD5]::Create()
    $hash = $md5.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($normalized))
    return -join ($hash | ForEach-Object { "{0:x2}" -f $_ })
}

function Generate-MetaFile([string]$targetPath, [string]$relPath) {
    $metaPath = "$targetPath.meta"
    $guid = Get-DeterministicGuid $relPath

    if (Test-Path -Path $targetPath -PathType Container) {
        $content = @"
fileFormatVersion: 2
guid: $guid
folderAsset: yes
DefaultImporter:
  externalObjects: {}
  userData: 
  assetBundleName: 
  assetBundleVariant: 
"@
    }
    else {
        $ext = [System.IO.Path]::GetExtension($targetPath).ToLowerInvariant()
        $importer = switch ($ext) {
            ".cs" {
@"
MonoImporter:
  externalObjects: {}
  serializedVersion: 2
  defaultReferences: []
  executionOrder: 0
  icon: {instanceID: 0}
  userData: 
  assetBundleName: 
  assetBundleVariant: 
"@
            }
            ".asmdef" {
@"
AssemblyDefinitionImporter:
  externalObjects: {}
  userData: 
  assetBundleName: 
  assetBundleVariant: 
"@
            }
            ".prefab" {
@"
PrefabImporter:
  externalObjects: {}
  userData:
  assetBundleName:
  assetBundleVariant:
"@
            }
            ".unity" { "DefaultImporter: {}" }
            ".uss" { "ScriptedImporter:
  serializedVersion: 2
  script: {fileID: 12385, guid: 0000000000000000e000000000000000, type: 0}" }
            ".otf" { "TrueTypeFontImporter:
  serializedVersion: 4
  includeFontData: 1" }
            ".png" { "TextureImporter:
  serializedVersion: 12
  mipmaps:
    enableMipMap: 0
  alphaIsTransparency: 1
  nPOTScale: 0" }
            ".wav" { "AudioImporter:
  serializedVersion: 7
  defaultSettings:
    serializedVersion: 2
    loadType: 0
    compressionFormat: 1
    quality: 1
    preloadAudioData: 1" }
            ".ktr" { "ScriptedImporter:
  serializedVersion: 2
  script: {fileID: 11500000, guid: $(Get-DeterministicGuid 'Editor/KtoryImporter.cs'), type: 3}" }
            ".asset" {
@"
NativeFormatImporter:
  externalObjects: {}
  mainObjectFileID: 11400000
  userData:
  assetBundleName:
  assetBundleVariant:
"@
            }
            default {
@"
TextScriptImporter:
  externalObjects: {}
  userData: 
  assetBundleName: 
  assetBundleVariant: 
"@
            }
        }

        $content = @"
fileFormatVersion: 2
guid: $guid
$importer
"@
    }

    Set-Content -Path $metaPath -Value $content -Encoding utf8 -NoNewline:$false
}

Write-Host ">>> Preparing temporary staging directory for unified com.ktory.unity package..."
$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("ktory-upm-" + [System.Guid]::NewGuid().ToString("N"))
$tempIndex = Join-Path ([System.IO.Path]::GetTempPath()) ("ktory-git-idx-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tempDir | Out-Null

try {
    # 1. Copy package.json from src/Ktory.Unity to package root
    Copy-Item -Path "src/Ktory.Unity/package.json" -Destination (Join-Path $tempDir "package.json")

    # 2. Copy Editor folder
    Copy-Item -Path "src/Ktory.Unity/Editor" -Destination (Join-Path $tempDir "Editor") -Recurse
    # Use the same square Ktory mark as the extension, without a runtime dependency.
    Copy-Item "src/Ktory.VSCode/icon.png" -Destination (Join-Path $tempDir "Editor/Welcome/Logo.png")

    # 3. Copy Unity Runtime integration and assembly boundaries (Core remains engine-independent).
    $targetRuntime = Join-Path $tempDir "Runtime"
    New-Item -ItemType Directory -Path $targetRuntime | Out-Null
    Get-ChildItem "src/Ktory.Unity/Runtime" | Where-Object { $_.Name -notin @("Core", "Core.meta") } | ForEach-Object {
        Copy-Item -Path $_.FullName -Destination $targetRuntime -Recurse
    }
    Copy-Item "src/Ktory.Managed" -Destination (Join-Path $targetRuntime "Managed") -Recurse
    if (!$StageTo -or $RequireAllPlatforms) {
        foreach ($lib in @("Windows/x86_64/ktory_ffi.dll", "macOS/libktory_ffi.dylib", "Linux/x86_64/libktory_ffi.so",
            "Android/arm64-v8a/libktory_ffi.so", "Android/armeabi-v7a/libktory_ffi.so", "Android/x86_64/libktory_ffi.so",
            "iOS/libktory_ffi.a", "WebGL/libktory_ffi.a")) {
            $binary = Join-Path $targetRuntime "Plugins/$lib"
            if (!(Test-Path $binary -PathType Leaf) -or !(Test-Path "$binary.meta" -PathType Leaf)) {
                throw "Missing native plugin or importer metadata for $lib. Run scripts/build-unity-native.py first."
            }
        }
    }

    # 5. Copy root documentation/license
    Copy-Item "src/Ktory.Unity/Samples~" -Destination (Join-Path $tempDir "Samples~") -Recurse
    # Both templates can be imported independently and together. Reuse the text/input
    # sources under a distinct namespace and package GUIDs, without a sample dependency.
    $stageSample = Join-Path $tempDir "Samples~/StageStandard"
    foreach ($file in @("TmpText", "TmpLinePresenter", "ButtonChoicePresenter", "LanguageFonts")) {
        $source = Get-Content "src/Ktory.Unity/Samples~/MinimalUI/UI/$file.cs" -Raw -Encoding utf8
        Set-Content -Path (Join-Path $stageSample "UI/$file.cs") -Value $source.Replace("namespace Ktory.Unity.MinimalUI", "namespace Ktory.Unity.Stage") -Encoding utf8 -NoNewline
    }
    $inputSource = Get-Content "src/Ktory.Unity/Samples~/MinimalUI/Input/MinimalUIInput.cs" -Raw -Encoding utf8
    Set-Content -Path (Join-Path $stageSample "StageInput.cs") -Value $inputSource.Replace("MinimalUIInput", "StageInput") -Encoding utf8 -NoNewline
    $resources = New-Item -ItemType Directory -Path (Join-Path $stageSample "Resources")
    Copy-Item "godot/addons/ktory/examples/stage_standard/observatory" -Destination (Join-Path $resources.FullName "KtoryStageDemo") -Recurse -Exclude "*.import", "*.uid", ".DS_Store"
    $demoFonts = "godot/addons/ktory/examples/minimal_ui/fonts"
    Copy-Item "$demoFonts/KtoryDemoSerif.otf" -Destination (Join-Path $resources.FullName "KtoryStageDemo")
    Copy-Item "$demoFonts/OFL.txt" -Destination $stageSample
    Copy-Item "docs/ktory.stage.v1.tags.json" -Destination $stageSample
    Copy-Item "docs/ktory.stage.v1.animations.json" -Destination $stageSample
    Copy-Item "src/Ktory.Unity/Tests" -Destination (Join-Path $tempDir "Tests") -Recurse
    # Maintain the guide in docs; adapt repository-relative sample links for the generated package.
    $debuggingGuide = Get-Content "docs/ktory-unity-debugging.md" -Raw -Encoding utf8
    $debuggingGuide = $debuggingGuide.Replace("(../src/Ktory.Unity/", "(")
    $debuggingGuide = $debuggingGuide.Replace("(ktory-unity-package.md)", "(USAGE.md)")
    Copy-Item "docs/ktory-unity-package.md" -Destination (Join-Path $tempDir "USAGE.md")
    Set-Content -Path (Join-Path $tempDir "DEBUGGING.md") -Value $debuggingGuide -Encoding utf8 -NoNewline
    if (Test-Path "README.md") {
        $packageReadme = Get-Content "README.md" -Raw -Encoding utf8
        $packageReadme = $packageReadme.Replace("(docs/ktory-unity-debugging.md)", "(DEBUGGING.md)")
        $packageReadme = $packageReadme.Replace("(docs/ktory-unity-package.md)", "(USAGE.md)")
        $packageReadme = $packageReadme.Replace("(docs/", "(https://github.com/Kutinana/Ktory/blob/main/docs/")
        $packageReadme = $packageReadme.Replace("(src/", "(https://github.com/Kutinana/Ktory/blob/main/src/")
        Set-Content -Path (Join-Path $tempDir "README.md") -Value $packageReadme -Encoding utf8 -NoNewline
    }
    if (Test-Path "LICENSE") { Copy-Item "LICENSE" -Destination (Join-Path $tempDir "LICENSE") }

    Write-Host ">>> Generating deterministic Unity .meta files for unified package..."
    $items = Get-ChildItem -Path $tempDir -Recurse | Where-Object { 
        if ($_.Name.EndsWith(".meta")) { return $false }
        $relPath = $_.FullName.Substring($tempDir.Length).TrimStart(@('\', '/')).Replace("\", "/")
        $segments = $relPath.Split('/')
        for ($i = 0; $i -lt $segments.Length; $i++) {
            $seg = $segments[$i]
            # Samples~ itself is ignored by Unity, but its children are imported via Package Manager.
            # MinimalUI.prefab references scripts using MD5(lowercase package-relative path,
            # forward slashes, UTF-8), exactly Get-DeterministicGuid above. Keep those GUIDs
            # when editing prefab YAML (or when saving it from the staged/imported package).
            if ($i -eq 0 -and $seg -eq "Samples~" -and $segments.Length -gt 1) { continue }
            # In Unity, files/folders starting with '.' or ending with '~' are ignored by the Asset Database,
            # and MUST NOT have .meta files generated for them (e.g. Samples~, .gitignore).
            if ($seg.StartsWith(".") -or $seg.EndsWith("~")) {
                return $false
            }
        }
        return $true
    }

    foreach ($item in $items) {
        $fullPath = $item.FullName
        $relPath = $fullPath.Substring($tempDir.Length).TrimStart(@('\', '/')).Replace("\", "/")
        if ($relPath.StartsWith("Runtime/Plugins/") -and (Test-Path -LiteralPath "$fullPath.meta")) {
            continue # Preserve the build script's platform/CPU selection.
        }
        # Preserve .cs asset references from packages that kept these types under Runtime/Core.
        if ($relPath.StartsWith("Runtime/Managed/")) { $relPath = $relPath.Replace("Runtime/Managed/", "Runtime/Core/") }
        if ($relPath -eq "Runtime/Native/KtorySequencer.cs") { $relPath = "Runtime/Core/Runtime/KtorySequencer.cs" }
        Generate-MetaFile -targetPath $fullPath -relPath $relPath
    }

    if ($StageTo) {
        $StageTo = [System.IO.Path]::GetFullPath($StageTo)
        if ($StageTo -eq [System.IO.Path]::GetPathRoot($StageTo) -or $StageTo -eq [System.IO.Path]::GetFullPath($repoRoot)) {
            throw "StageTo must be a dedicated package output directory."
        }
        if (Test-Path $StageTo) { Remove-Item -LiteralPath $StageTo -Recurse -Force }
        New-Item -ItemType Directory -Path $StageTo -Force | Out-Null
        Copy-Item -Path (Join-Path $tempDir "*") -Destination $StageTo -Recurse -Force
        Write-Host ">>> Staged com.ktory.unity at $StageTo"
        return
    }

    Write-Host ">>> Updating branch '$BranchName' via Git plumbing..."
    $currentHead = (git rev-parse HEAD).Trim()

    # Create / update branch using isolated index outside of tempDir
    $prevIndex = $env:GIT_INDEX_FILE
    $env:GIT_INDEX_FILE = $tempIndex

    try {
        Invoke-PackageGit --work-tree=$tempDir add -f -A
        $tree = (Invoke-PackageGit write-tree).Trim()
        $commitMessage = "chore(upm): publish unified com.ktory.unity from $currentHead"

        # A fresh CI checkout has the published parent under refs/remotes.
        $parentArgs = @()
        foreach ($ref in @("refs/heads/$BranchName", "refs/remotes/$RemoteName/$BranchName")) {
            & git show-ref --verify --quiet $ref
            if ($LASTEXITCODE -eq 0) {
                $parentArgs = @("-p", (Invoke-PackageGit rev-parse $ref).Trim())
                break
            }
        }
        $commit = (Invoke-PackageGit commit-tree $tree @parentArgs -m $commitMessage).Trim()
        Invoke-PackageGit update-ref "refs/heads/$BranchName" $commit
        Write-Host ">>> Successfully updated branch '$BranchName' to commit $commit"
    }
    finally {
        if ($prevIndex) {
            $env:GIT_INDEX_FILE = $prevIndex
        } else {
            Remove-Item env:GIT_INDEX_FILE -ErrorAction SilentlyContinue
        }
        Remove-Item -Path $tempIndex -Force -ErrorAction SilentlyContinue
    }

    if ($Push) {
        Write-Host ">>> Pushing '$BranchName' to $RemoteName..."
        Invoke-PackageGit push $RemoteName $BranchName
    }
}
finally {
    Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ">>> Done! Unity manifest.json now needs ONLY ONE dependency:"
Write-Host "    `"com.ktory.unity`": `"https://github.com/Kutinana/Ktory.git#$BranchName`""
