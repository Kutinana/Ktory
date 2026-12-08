$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $false

$manifest = Join-Path (Split-Path -Parent $PSScriptRoot) "Cargo.toml"
$cargoArgs = @("run", "--quiet", "--locked", "--manifest-path", $manifest,
    "-p", "ktory-conformance", "--bin", "migrate-ktory", "--")
& cargo @cargoArgs @args
exit $LASTEXITCODE
