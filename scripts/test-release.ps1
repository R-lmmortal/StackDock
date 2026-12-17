param(
    [string]$OutputDirectory = ".",
    [switch]$TestInstaller
)
$ErrorActionPreference = "Stop"
$dest = (Resolve-Path -LiteralPath $OutputDirectory).Path
$portable = Join-Path $dest "stackdock.exe"
$version = (Get-Content "$PSScriptRoot\..\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json).version
$setupName = "StackDock_$($version)_x64-setup.exe"

function Test-ReleaseFiles {
    $sumPath = Join-Path $dest "SHA256SUMS.txt"
    if ([IO.File]::ReadAllBytes($sumPath) -contains 13) { throw "SHA256SUMS.txt must use LF line endings" }
    $lines = @(Get-Content -LiteralPath $sumPath)
    $names = @("stackdock.exe", $setupName, "THIRD_PARTY_NOTICES.txt")
    if ($lines.Count -ne $names.Count) { throw "Unexpected checksum count" }
    foreach ($name in $names) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $dest $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        if ("$hash  $name" -cnotin $lines) { throw "Checksum mismatch for $name" }
    }
    $text = Get-Content -LiteralPath (Join-Path $dest "THIRD_PARTY_NOTICES.txt") -Raw -Encoding utf8
    foreach ($required in @("SIL OPEN FONT LICENSE", "npm react@", "Cargo tauri@", "npm geist@", "Mozilla Public License")) {
        if (-not $text.Contains($required)) { throw "Missing notice: $required" }
    }
    Write-Host "Release checksums and notices verified."
}

function Test-AppStartup([string]$Path) {
    $env:STACKDOCK_DATA_DIR = Join-Path $work ([guid]::NewGuid().ToString())
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $env:STACKDOCK_DATA_DIR "webview"
    $app = Start-Process -FilePath $Path -PassThru -WindowStyle Hidden
    try {
        $db = Join-Path $env:STACKDOCK_DATA_DIR "data.db"
        $deadline = (Get-Date).AddSeconds(45)
        do {
            if ($app.HasExited) { throw "StackDock exited during startup" }
            $webview = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='msedgewebview2.exe'"
            if ($webview -and (Test-Path -LiteralPath $db)) {
                if ($app.WaitForExit(2000)) { throw "StackDock exited after creating WebView2" }
                Write-Host "Verified SQLite and WebView2 startup: $Path"
                return
            }
            Start-Sleep -Milliseconds 500
        } while ((Get-Date) -lt $deadline)
        throw "StackDock startup timed out"
    } finally {
        if (-not $app.HasExited) { $app.Kill($true) }
        $app.WaitForExit()
    }
}

function Test-InstallerLifecycle {
    $install = Join-Path $work "installed"
    $binary = Join-Path $install "stackdock.exe"
    $uninstaller = Join-Path $install "uninstall.exe"
    $setup = Start-Process -FilePath (Join-Path $dest $setupName) -ArgumentList "/S /NS /D=$install" -Wait -PassThru -WindowStyle Hidden
    if ($setup.ExitCode -ne 0) { throw "Installer exit code $($setup.ExitCode)" }
    try {
        node "$PSScriptRoot\compare-windows-builds.mjs" $portable $binary
        if ($LASTEXITCODE -ne 0) { throw "Installed binary differs" }
        Test-AppStartup $binary
    } finally {
        $remove = Start-Process -FilePath $uninstaller -ArgumentList "/S" -Wait -PassThru -WindowStyle Hidden
        if ($remove.ExitCode -ne 0 -or (Test-Path $binary) -or (Test-Path $uninstaller)) {
            throw "Silent uninstall failed"
        }
    }
    Write-Host "Installed binary verified and uninstalled."
}

Test-ReleaseFiles
if (-not $TestInstaller) { return }
if (Get-Process -Name stackdock -ErrorAction SilentlyContinue) { throw "Use a clean Windows session" }
if (Test-Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StackDock") {
    throw "Use a clean Windows profile without an existing installation"
}
$work = Join-Path ([IO.Path]::GetTempPath()) ("StackDock-smoke-" + [guid]::NewGuid())
$oldData = $env:STACKDOCK_DATA_DIR
$oldWebView = $env:WEBVIEW2_USER_DATA_FOLDER
try {
    Test-AppStartup $portable
    Test-InstallerLifecycle
} finally {
    $env:STACKDOCK_DATA_DIR = $oldData
    $env:WEBVIEW2_USER_DATA_FOLDER = $oldWebView
}
