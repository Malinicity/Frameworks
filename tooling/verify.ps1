param([Parameter(Mandatory=$true)][string]$Godot)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$Godot = (Resolve-Path -LiteralPath $Godot).Path
function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed: $LASTEXITCODE" }
}
function Invoke-Godot([string[]]$Arguments, [string[]]$Markers) {
    $output = & $Godot @Arguments 2>&1 | Out-String
    $code = $LASTEXITCODE
    Write-Host $output
    if ($code -ne 0 -or $output -match '(?m)^\s*(ERROR:|SCRIPT ERROR:|WARNING:.*(ObjectDB|leaked))') {
        throw "Godot execution failed: $code"
    }
    foreach ($marker in $Markers) {
        if (-not $output.Contains($marker)) { throw "Missing evidence: $marker" }
    }
}
$version = (& $Godot --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $version -notmatch '^4\.7\.2\.stable\.') { throw "Unexpected Godot: $version" }
Invoke-Checked 'cargo' @('xtask','verify')
$bin = 'project/addons/frameworks/bin'
New-Item -ItemType Directory -Force -Path $bin | Out-Null
Invoke-Checked 'cargo' @('build','-p','godot_adapter','--features','editor','--target','x86_64-pc-windows-msvc')
Copy-Item 'target/x86_64-pc-windows-msvc/debug/frameworks.dll' "$bin/frameworks.dll" -Force
Invoke-Godot @('--headless','--path','project','--editor','--import') @('FRAMEWORKS_EDITOR_ATTACHED','FRAMEWORKS_EDITOR_DETACHED')
Invoke-Godot @('--headless','--path','project','--script','res://tests/native.gd') @('FRAMEWORKS_NATIVE_PASS')
Invoke-Godot @('--headless','--path','project','--script','res://tests/emission.gd') @('FRAMEWORKS_EMISSION_PASS')
Invoke-Checked 'cargo' @('build','-p','godot_adapter','--no-default-features','--release','--target','x86_64-pc-windows-msvc')
Copy-Item 'target/x86_64-pc-windows-msvc/release/frameworks.dll' "$bin/frameworks.dll" -Force
Invoke-Godot @('--headless','--path','project','--script','res://tests/runtime.gd') @('FRAMEWORKS_RUNTIME_PASS')
# Restore the editor development library for interactive use.
Copy-Item 'target/x86_64-pc-windows-msvc/debug/frameworks.dll' "$bin/frameworks.dll" -Force
