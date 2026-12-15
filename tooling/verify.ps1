[CmdletBinding()]
param(
    [string]$Godot,
    [ValidateSet('Verify','Editor')]
    [string]$Mode = 'Verify',
    [switch]$Open
)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
$transcript = $false
try {
    if (-not $IsWindows) { throw 'Windows x86_64 is the current development target.' }
    $logDir = Join-Path (Get-Location).Path 'artifacts/local'
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
    Start-Transcript -Path (Join-Path $logDir 'verify.log') | Out-Null
    $transcript = $true
    function Invoke-Checked([string]$Program, [string[]]$Arguments) {
        & $Program @Arguments
        if ($LASTEXITCODE -ne 0) { throw "$Program failed: $LASTEXITCODE" }
    }
    function Resolve-Godot {
        $candidates = @()
        if ($Godot) {
            $candidates += $Godot
        } elseif ($env:GODOT_EXE) {
            $candidates += $env:GODOT_EXE
        } else {
            $steam = Join-Path $( [Environment]::GetFolderPath('ProgramFilesX86') ) 'Steam\steamapps\common\Godot Engine'
            $candidates += (Join-Path $steam 'godot.windows.opt.tools.64.console.exe')
            $candidates += (Join-Path $steam 'godot.windows.opt.tools.64.exe')
            foreach ($name in @('godot','godot4')) {
                $cmd = Get-Command $name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
                if ($cmd) { $candidates += $cmd.Source }
            }
        }
        foreach ($path in $candidates) {
            if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { continue }
            $resolved = (Resolve-Path -LiteralPath $path).Path
            $console = Join-Path (Split-Path $resolved) (([IO.Path]::GetFileNameWithoutExtension($resolved)) + '.console.exe')
            if (Test-Path -LiteralPath $console -PathType Leaf) { return $console }
            return $resolved
        }
        throw 'Godot not found. Supply -Godot with the Godot 4.7.2 executable path.'
    }
    function Invoke-Godot([string]$Name, [string[]]$Arguments, [string[]]$Markers) {
        $log = Join-Path $logDir "$Name.log"
        & $engine @Arguments 2>&1 | Tee-Object -FilePath $log | Out-Host
        $code = $LASTEXITCODE
        $output = Get-Content -LiteralPath $log -Raw
        if ($code -ne 0 -or $output -match '(?m)^\s*(ERROR:|SCRIPT ERROR:|WARNING:.*(ObjectDB|leaked))') {
            throw "Godot $Name failed: $code. See $log"
        }
        foreach ($marker in $Markers) {
            if (-not $output.Contains($marker)) { throw "Missing evidence: $marker in $log" }
        }
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'Rust is missing. Install Rust via rustup.rs with the Windows MSVC toolchain, then reopen PowerShell.'
    }
    $hostInfo = (& rustc -vV | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $hostInfo -notmatch '(?m)^host: x86_64-pc-windows-msvc\s*$') {
        throw "Expected x86_64-pc-windows-msvc Rust host: $hostInfo"
    }
    Write-Host $hostInfo
    if (Get-Command git -ErrorAction SilentlyContinue) {
        Invoke-Checked 'git' @('rev-parse','HEAD')
        Invoke-Checked 'git' @('status','--short')
    }
    $engine = Resolve-Godot
    $version = (& $engine --version | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $version -notmatch '^4\.7\.2\.stable\.') { throw "Unexpected Godot: $version" }
    Write-Host "Godot: $version ($engine)"
    Write-Host "Mode: $Mode"
    if ($Mode -eq 'Verify') {
        Invoke-Checked 'cargo' @('xtask','verify')
    } else {
        Write-Host 'Full verification NOT_RUN (editor build only).'
    }
    # The default Cargo target is the verified native host. Do not pass
    # --target here: that would compile dependencies again in another directory.
    $targetDir = if ($env:CARGO_TARGET_DIR) {
        [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR)
    } else {
        Join-Path (Get-Location).Path 'target'
    }
    $bin = 'project/addons/frameworks/bin'
    New-Item -ItemType Directory -Force -Path $bin | Out-Null
    Invoke-Checked 'cargo' @('build','-p','godot_adapter','--features','editor')
    $editorDll = Join-Path $targetDir 'debug/frameworks.dll'
    $installedDll = Join-Path $bin 'frameworks.dll'
    Copy-Item $editorDll $installedDll -Force
    if ($Mode -eq 'Verify') {
        Invoke-Godot 'editor-import' @('--headless','--path','project','--editor','--import') @('FRAMEWORKS_EDITOR_ATTACHED','FRAMEWORKS_EDITOR_DETACHED')
        Invoke-Godot 'native' @('--headless','--path','project','--script','res://tests/native.gd') @('FRAMEWORKS_NATIVE_PASS')
        Invoke-Godot 'emission' @('--headless','--path','project','--script','res://tests/emission.gd') @('FRAMEWORKS_EMISSION_PASS')
        Invoke-Checked 'cargo' @('build','-p','godot_adapter','--no-default-features','--release')
        Copy-Item (Join-Path $targetDir 'release/frameworks.dll') $installedDll -Force
        try {
            Invoke-Godot 'runtime' @('--headless','--path','project','--script','res://tests/runtime.gd') @('FRAMEWORKS_RUNTIME_PASS')
        } finally {
            Copy-Item $editorDll $installedDll -Force
        }
        Write-Host 'FRAMEWORKS_LOCAL_VERIFY_PASS (current automated scope; GUI and export not included).'
    } else {
        Write-Host 'FRAMEWORKS_EDITOR_BUILD_PASS (native tests NOT_RUN).'
    }
    if ($Open) {
        $projectPath = Join-Path (Get-Location).Path 'project'
        Start-Process -FilePath $engine -ArgumentList @('--editor','--path',('"{0}"' -f $projectPath))
    }
} catch {
    Write-Host "FRAMEWORKS_LOCAL_FAIL: $_"
    throw
} finally {
    if ($transcript) { Stop-Transcript | Out-Null }
    Pop-Location
}
