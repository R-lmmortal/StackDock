<#
.SYNOPSIS
    Samples the private working set of a StackDock release build and its WebView2 processes.

.DESCRIPTION
    Each round starts the executable with a fresh STACKDOCK_DATA_DIR and WebView2 user data
    folder, walks the process tree from the host PID, labels every msedgewebview2.exe process by
    its --type switch and appends one CSV row per process per sample. The test instance and its
    temporary folders are removed at the end of each round.

    The script opens, minimizes, restores and closes real windows. Quit any other StackDock
    instance first: the single-instance lock would otherwise wake that one instead.

    -Mode states  open 30 s, minimized 60 s, restored 30 s, closed to tray 60 s, reopened 30 s
    -Mode idle    window open for -IdleOpenMinutes (every 30 s), then tray for -IdleTrayMinutes
    -Mode quick   open 30 s and 90 s, minimized 30 s, restored 30 s; use with -BrowserArgs to
                  compare WebView2 switches (appends to -OutCsv, labelled with -Variant)

.EXAMPLE
    .\scripts\measure-memory-windows.ps1 -Exe .\.release\stackdock.exe -OutCsv .\mem.csv -Mode states
.EXAMPLE
    .\scripts\measure-memory-windows.ps1 -Exe .\.release\stackdock.exe -OutCsv .\mem.csv -Mode quick -Variant in-process-gpu -BrowserArgs --in-process-gpu
#>
param(
    [Parameter(Mandatory)] [string]$Exe,
    [Parameter(Mandatory)] [string]$OutCsv,
    [ValidateSet('states', 'idle', 'quick')] [string]$Mode = 'states',
    [string]$BrowserArgs = '',
    [string]$Variant = 'baseline',
    [int]$Rounds = 3,
    [int]$IdleOpenMinutes = 15,
    [int]$IdleTrayMinutes = 10
)
$ErrorActionPreference = 'Stop'

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class W32 {
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
}
'@

function Get-Tree([int]$RootPid) {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine
    $byParent = $all | Group-Object ParentProcessId -AsHashTable -AsString
    $out = @(); $queue = [System.Collections.Generic.Queue[int]]::new(); $queue.Enqueue($RootPid)
    $root = $all | Where-Object ProcessId -eq $RootPid
    if (-not $root) { return @() }
    $out += $root
    while ($queue.Count) {
        $p = $queue.Dequeue()
        foreach ($c in @($byParent["$p"])) { if ($c) { $out += $c; $queue.Enqueue([int]$c.ProcessId) } }
    }
    $out
}

function Get-Role($proc) {
    if ($proc.Name -ieq 'stackdock.exe') { return 'host' }
    $cl = [string]$proc.CommandLine
    if ($cl -notmatch '--type=([\w-]+)') { return 'webview-browser' }
    $type = $Matches[1]
    if ($type -eq 'utility' -and $cl -match '--utility-sub-type=([\w.]+)') {
        return 'utility:' + (($Matches[1] -split '\.')[0])
    }
    switch ($type) { 'gpu-process' { 'gpu' } 'crashpad-handler' { 'crashpad' } default { $type } }
}

function Write-Sample([int]$RootPid, [string]$Round, [string]$State, [double]$Elapsed) {
    $tree = Get-Tree $RootPid
    $ids = @{}; foreach ($p in $tree) { $ids[[int]$p.ProcessId] = $p }
    $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Property IDProcess, WorkingSetPrivate, WorkingSet, PrivateBytes |
        Where-Object { $ids.ContainsKey([int]$_.IDProcess) }
    $rows = foreach ($c in $perf) {
        [pscustomobject]@{
            variant = $Variant; round = $Round; state = $State; elapsed_s = [math]::Round($Elapsed)
            pid = $c.IDProcess; role = Get-Role $ids[[int]$c.IDProcess]
            ws_private = $c.WorkingSetPrivate; ws = $c.WorkingSet; private_bytes = $c.PrivateBytes
        }
    }
    $rows | Export-Csv -Path $OutCsv -Append -NoTypeInformation -Encoding utf8
    $sum = ($rows | Measure-Object ws_private -Sum).Sum / 1MB
    Write-Host ("{0,-3} {1,-14} t={2,5}s procs={3} ws_private={4,8:N2} MiB" -f $Round, $State, [math]::Round($Elapsed), @($rows).Count, $sum)
}

function Get-MainWindow([int]$HostPid) {
    for ($i = 0; $i -lt 40; $i++) {
        $p = Get-Process -Id $HostPid; $p.Refresh()
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { return $p.MainWindowHandle }
        Start-Sleep -Milliseconds 250
    }
    throw "main window not found"
}

function Start-Round([string]$Tag) {
    if (Get-Process stackdock -ErrorAction SilentlyContinue) { throw 'another StackDock instance is running' }
    $sample = Join-Path $env:TEMP ("StackDock-sample-" + [guid]::NewGuid())
    $env:STACKDOCK_DATA_DIR = Join-Path $sample 'data'
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $sample 'webview'
    if ($BrowserArgs) {
        # Keep wry's defaults: the environment variable may replace them.
        $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection $BrowserArgs"
    } else { Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue }
    $app = Start-Process -FilePath $Exe -PassThru
    [pscustomobject]@{ Pid = $app.Id; Dir = $sample; Start = Get-Date }
}

function Stop-Round($r) {
    & taskkill.exe /PID $r.Pid /T /F *> $null
    for ($i = 0; $i -lt 40 -and (Get-Process -Id $r.Pid -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
    Start-Sleep -Seconds 3
    $left = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
        Where-Object { $_.CommandLine -like "*$($r.Dir)*" }
    if ($left) { $left | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }; Start-Sleep 2 }
    if (-not (Test-Path (Join-Path $r.Dir 'webview'))) { Write-Warning "WebView2 profile was not created in the sample folder" }
    Remove-Item -Recurse -Force $r.Dir -ErrorAction SilentlyContinue
}

function Elapsed($r) { ((Get-Date) - $r.Start).TotalSeconds }

if ((Test-Path $OutCsv) -and $Mode -ne 'quick') { Remove-Item $OutCsv }

if ($Mode -eq 'quick') {
    for ($n = 1; $n -le $Rounds; $n++) {
        $tag = "r$n"; $r = Start-Round $tag
        try {
            Start-Sleep -Seconds 30
            Write-Sample $r.Pid $tag 'open_30s' (Elapsed $r)
            if ($n -eq 1) {
                Get-Tree $r.Pid | Where-Object Name -eq 'msedgewebview2.exe' | Select-Object -First 1 |
                    ForEach-Object { Write-Host ("browser cmd: " + ([string]$_.CommandLine).Substring(0, [Math]::Min(400, ([string]$_.CommandLine).Length))) }
            }
            Start-Sleep -Seconds 60
            Write-Sample $r.Pid $tag 'open_90s' (Elapsed $r)
            $h = Get-MainWindow $r.Pid
            [void][W32]::ShowWindow($h, 6)
            Start-Sleep -Seconds 30
            Write-Sample $r.Pid $tag 'minimized_30s' (Elapsed $r)
            [void][W32]::ShowWindow($h, 9)
            Start-Sleep -Seconds 30
            Write-Sample $r.Pid $tag 'restored_30s' (Elapsed $r)
        } finally { Stop-Round $r }
        Start-Sleep -Seconds 5
    }
} elseif ($Mode -eq 'states') {
    for ($n = 1; $n -le $Rounds; $n++) {
        $tag = "r$n"; $r = Start-Round $tag
        try {
            Start-Sleep -Seconds 30
            Write-Sample $r.Pid $tag 'open_30s' (Elapsed $r)

            $h = Get-MainWindow $r.Pid
            [void][W32]::ShowWindow($h, 6)   # SW_MINIMIZE
            Start-Sleep -Seconds 60
            if (-not [W32]::IsIconic($h)) { Write-Warning 'window did not minimize' }
            Write-Sample $r.Pid $tag 'minimized_60s' (Elapsed $r)

            [void][W32]::ShowWindow($h, 9)   # SW_RESTORE
            Start-Sleep -Seconds 30
            Write-Sample $r.Pid $tag 'restored_30s' (Elapsed $r)

            [void][W32]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)   # WM_CLOSE -> tray
            Start-Sleep -Seconds 60
            if (-not (Get-Process -Id $r.Pid -ErrorAction SilentlyContinue)) { throw 'host exited on close' }
            Write-Sample $r.Pid $tag 'tray_60s' (Elapsed $r)

            Start-Process -FilePath $Exe   # second launch wakes the running instance
            Start-Sleep -Seconds 30
            Write-Sample $r.Pid $tag 'reopened_30s' (Elapsed $r)
        } finally { Stop-Round $r }
        Start-Sleep -Seconds 5
    }
} else {
    $r = Start-Round 'idle'
    try {
        $end = (Get-Date).AddMinutes($IdleOpenMinutes)
        while ((Get-Date) -lt $end) { Start-Sleep -Seconds 30; Write-Sample $r.Pid 'idle' 'open' (Elapsed $r) }
        $h = Get-MainWindow $r.Pid
        [void][W32]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        $end = (Get-Date).AddMinutes($IdleTrayMinutes)
        while ((Get-Date) -lt $end) { Start-Sleep -Seconds 60; Write-Sample $r.Pid 'idle' 'tray' (Elapsed $r) }
    } finally { Stop-Round $r }
}
Write-Host "done -> $OutCsv"
