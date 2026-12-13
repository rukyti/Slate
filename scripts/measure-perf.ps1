<#
.SYNOPSIS
  Idle CPU / memory / cold-start measurement for Slate on Windows.

.DESCRIPTION
  Launches Slate (or attaches to a running instance) and samples the WHOLE process tree:
  slate.exe plus its msedgewebview2.exe children (browser, renderer, GPU, utility processes),
  discovered through Win32_Process.ParentProcessId (CIM), with creation-time checks against
  PID reuse.

  Per sample:
    * CPU      : UserModeTime + KernelModeTime deltas (Win32_Process), averaged over the window
    * Memory   : Working set (WorkingSetSize), private working set
                 (Win32_PerfFormattedData_PerfProc_Process.WorkingSetPrivate), shared working set
                 (= working set - private working set), private bytes / commit (PrivatePageCount)
  Cold start   : time from Start-Process to the first visible top-level window owned by
                 slate.exe (EnumWindows + IsWindowVisible, 20 ms polling). This is window
                 creation, not first paint of the WebView content.

  Writes a markdown table to stdout and <OutDir>\perf-<timestamp>.md / .json.
  Never fabricate numbers: paste the generated markdown into docs/PERFORMANCE.md as is.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\measure-perf.ps1
  powershell -ExecutionPolicy Bypass -File scripts\measure-perf.ps1 -Exe .\target\release\slate.exe -Label "widget idle, 20 tasks"
  powershell -ExecutionPolicy Bypass -File scripts\measure-perf.ps1 -Attach (Get-Process slate).Id
#>
[CmdletBinding()]
param(
  [string]$Exe = (Join-Path $env:LOCALAPPDATA 'Slate\slate.exe'),
  [string[]]$Arguments = @(),
  [int]$Duration = 60,
  [double]$Interval = 1,
  [int]$Settle = 10,
  [int]$StartupTimeout = 30,
  [string]$OutDir = 'perf\raw',
  [string]$Label = '',
  [int]$Attach = 0,
  [switch]$KeepRunning
)

Set-StrictMode -Version 3
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SlatePerfWin32 {
  delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  public static int CountVisibleTopLevelWindows(uint pid) {
    int n = 0;
    EnumWindows((h, l) => {
      uint owner; GetWindowThreadProcessId(h, out owner);
      if (owner == pid && IsWindowVisible(h)) n++;
      return true;
    }, IntPtr.Zero);
    return n;
  }
}
'@

function Get-Tree([int]$RootPid) {
  # One CIM query per sample; returns the root and all descendants.
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CreationDate,
    UserModeTime, KernelModeTime, WorkingSetSize, PrivatePageCount, CommandLine
  $byParent = @{}
  $byId = @{}
  foreach ($p in $all) {
    $byId[[int]$p.ProcessId] = $p
    $pp = [int]$p.ParentProcessId
    if (-not $byParent.ContainsKey($pp)) { $byParent[$pp] = New-Object System.Collections.ArrayList }
    [void]$byParent[$pp].Add($p)
  }
  $out = New-Object System.Collections.ArrayList
  if (-not $byId.ContainsKey($RootPid)) { return $out }
  $queue = New-Object System.Collections.Queue
  $queue.Enqueue($byId[$RootPid])
  while ($queue.Count -gt 0) {
    $cur = $queue.Dequeue()
    [void]$out.Add($cur)
    if ($byParent.ContainsKey([int]$cur.ProcessId)) {
      foreach ($c in $byParent[[int]$cur.ProcessId]) {
        # Guard against PID reuse: a child cannot be older than its parent.
        if ($c.CreationDate -ge $cur.CreationDate -and $c.ProcessId -ne $cur.ProcessId) { $queue.Enqueue($c) }
      }
    }
  }
  return $out
}

function Get-PrivateWorkingSet {
  # IDProcess -> private working set bytes (formatted perf counters; instance names are ambiguous,
  # so key by PID).
  $map = @{}
  foreach ($r in Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Property IDProcess, WorkingSetPrivate) {
    $map[[int]$r.IDProcess] = [int64]$r.WorkingSetPrivate
  }
  return $map
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$base = Join-Path $OutDir "perf-$stamp"
$startupMs = $null
$startupMethod = 'not measured'
$launched = $null

if ($Attach -ne 0) {
  $rootPid = $Attach
  $proc = Get-Process -Id $rootPid
  $binary = $proc.Path
  $startupMethod = 'not measured (-Attach)'
} else {
  if (-not (Test-Path $Exe)) { throw "Slate executable not found: $Exe" }
  $binary = (Resolve-Path $Exe).Path
  if (Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($binary)) -ErrorAction SilentlyContinue) {
    Write-Warning 'Slate is already running; single-instance handoff would make the new process exit. Close it first for a cold-start measurement.'
  }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if ($Arguments.Count -gt 0) {
    $launched = Start-Process -FilePath $binary -ArgumentList $Arguments -PassThru
  } else {
    $launched = Start-Process -FilePath $binary -PassThru
  }
  $rootPid = $launched.Id
  $startupMethod = 'EnumWindows: first visible top-level window owned by slate.exe (20 ms polling)'
  while ($sw.Elapsed.TotalSeconds -lt $StartupTimeout) {
    if ([SlatePerfWin32]::CountVisibleTopLevelWindows([uint32]$rootPid) -gt 0) {
      $startupMs = [int]$sw.Elapsed.TotalMilliseconds
      break
    }
    if ($launched.HasExited) { throw "Slate exited during startup (exit code $($launched.ExitCode))" }
    Start-Sleep -Milliseconds 20
  }
  if ($null -eq $startupMs) { $startupMethod += ": no visible window within $StartupTimeout s" }
  Write-Host "measure-perf: startup $(if ($startupMs) { "$startupMs ms" } else { 'n/a' }); settling $Settle s"
  Start-Sleep -Seconds $Settle
}

Write-Host "measure-perf: sampling pid $rootPid tree for $Duration s every $Interval s"

$procs = @{}
$samples = New-Object System.Collections.ArrayList
$clock = [Diagnostics.Stopwatch]::StartNew()
$nextT = 0.0
while ($true) {
  $t = $clock.Elapsed.TotalSeconds
  $tree = Get-Tree $rootPid
  if ($tree.Count -eq 0) { Write-Warning 'process tree is gone'; break }
  $pws = Get-PrivateWorkingSet
  $tot = @{ ws = [int64]0; pws = [int64]0; shared = [int64]0; commit = [int64]0 }
  foreach ($p in $tree) {
    $id = [int]$p.ProcessId
    $cpu100ns = [int64]$p.UserModeTime + [int64]$p.KernelModeTime
    $ws = [int64]$p.WorkingSetSize
    $priv = if ($pws.ContainsKey($id)) { $pws[$id] } else { [int64]0 }
    $commit = [int64]$p.PrivatePageCount
    $mem = @{ ws = $ws; pws = $priv; shared = [Math]::Max([int64]0, $ws - $priv); commit = $commit }
    if (-not $procs.ContainsKey($id)) {
      $procs[$id] = @{ pid = $id; ppid = [int]$p.ParentProcessId; name = $p.Name; firstCpu = $cpu100ns; firstT = $t;
        cmd = if ($p.CommandLine) { $p.CommandLine.Substring(0, [Math]::Min(160, $p.CommandLine.Length)) } else { '' };
        mems = New-Object System.Collections.ArrayList }
    }
    $e = $procs[$id]
    $e.lastCpu = $cpu100ns; $e.lastT = $t; $e.last = $mem
    [void]$e.mems.Add($mem)
    foreach ($k in @('ws', 'pws', 'shared', 'commit')) { $tot[$k] += $mem[$k] }
  }
  [void]$samples.Add([ordered]@{ t = [Math]::Round($t, 3); nprocs = $tree.Count; ws = $tot.ws; pws = $tot.pws; shared = $tot.shared; commit = $tot.commit })
  if ($t -ge $Duration) { break }
  $nextT += $Interval
  $sleepMs = [int](($nextT - $clock.Elapsed.TotalSeconds) * 1000)
  if ($sleepMs -gt 0) { Start-Sleep -Milliseconds $sleepMs }
}

$window = if ($samples.Count -gt 1) { $samples[$samples.Count - 1].t - $samples[0].t } else { 0 }
$cores = [Environment]::ProcessorCount
$rows = @()
$totalCpuSec = 0.0
foreach ($e in $procs.Values) {
  $cpuSec = ($e.lastCpu - $e.firstCpu) / 1e7
  $totalCpuSec += $cpuSec
  $rows += [ordered]@{
    pid = $e.pid; ppid = $e.ppid; name = $e.name; cmd = $e.cmd
    observed_s = [Math]::Round($e.lastT - $e.firstT, 1)
    cpu_seconds = [Math]::Round($cpuSec, 3)
    cpu_percent_avg_one_core = if ($window -gt 0) { [Math]::Round($cpuSec / $window * 100, 3) } else { $null }
    working_set_bytes = $e.last.ws; private_working_set_bytes = $e.last.pws
    shared_working_set_bytes = $e.last.shared; private_bytes_commit = $e.last.commit
    max_private_working_set_bytes = ($e.mems | ForEach-Object { $_.pws } | Measure-Object -Maximum).Maximum
  }
}
$rows = @($rows | Sort-Object -Property { $_.private_working_set_bytes } -Descending)

function Stat([string]$key) {
  $m = $samples | ForEach-Object { $_[$key] } | Measure-Object -Minimum -Maximum -Average
  [ordered]@{ min = $m.Minimum; mean = [int64]$m.Average; max = $m.Maximum; last = $samples[$samples.Count - 1][$key] }
}
$cpuAvg = if ($window -gt 0) { [Math]::Round($totalCpuSec / $window * 100, 3) } else { $null }
$os = Get-CimInstance Win32_OperatingSystem -Property Caption, Version
$result = [ordered]@{
  tool = 'scripts/measure-perf.ps1'; version = 1; label = $Label; binary = $binary; root_pid = $rootPid
  started_utc = (Get-Date).ToUniversalTime().AddSeconds(-$window).ToString('yyyy-MM-ddTHH:mm:ssZ')
  host = [ordered]@{ os = "$($os.Caption) $($os.Version)"; cpus = $cores }
  settle_s = $Settle; window_s = [Math]::Round($window, 2); interval_s = $Interval
  startup_ms = $startupMs; startup_method = $startupMethod
  totals = [ordered]@{
    cpu_percent_avg_one_core = $cpuAvg
    cpu_percent_avg_all_cores = if ($null -ne $cpuAvg) { [Math]::Round($cpuAvg / $cores, 3) } else { $null }
    cpu_seconds = [Math]::Round($totalCpuSec, 3)
    working_set_bytes = Stat 'ws'; private_working_set_bytes = Stat 'pws'
    shared_working_set_bytes = Stat 'shared'; private_bytes_commit = Stat 'commit'
    nprocs_max = ($samples | ForEach-Object { $_.nprocs } | Measure-Object -Maximum).Maximum
  }
  processes = $rows
  samples = $samples
}
$result | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 "$base.json"

function MB($b) { '{0:N1}' -f ($b / 1MB) }
$L = New-Object System.Collections.Generic.List[string]
$L.Add("## Slate perf sample $($result.started_utc)$(if ($Label) { ": $Label" })")
$L.Add('')
$L.Add("- Binary: ``$binary`` (root pid $rootPid)")
$L.Add("- Host: $($result.host.os), $cores logical CPUs")
$L.Add("- Window: $($result.window_s) s after $Settle s settle, $Interval s interval, $($samples.Count) samples")
$L.Add("- Cold start: $(if ($null -ne $startupMs) { "$startupMs ms" } else { 'n/a' }) ($startupMethod)")
$L.Add('')
$L.Add('| PID | Process | CPU avg % (1 core) | CPU s | Working set MB | Private WS MB | Shared WS MB | Private bytes MB |')
$L.Add('|---:|---|---:|---:|---:|---:|---:|---:|')
foreach ($r in $rows) {
  $cpu = if ($null -ne $r.cpu_percent_avg_one_core) { '{0:N2}' -f $r.cpu_percent_avg_one_core } else { 'n/a' }
  $L.Add("| $($r.pid) | $($r.name) | $cpu | $('{0:N2}' -f $r.cpu_seconds) | $(MB $r.working_set_bytes) | $(MB $r.private_working_set_bytes) | $(MB $r.shared_working_set_bytes) | $(MB $r.private_bytes_commit) |")
}
$T = $result.totals
$cpuS = if ($null -ne $cpuAvg) { '{0:N2}' -f $cpuAvg } else { 'n/a' }
$L.Add("| | **Whole tree ($($T.nprocs_max) procs max)** | **$cpuS** | **$('{0:N2}' -f $T.cpu_seconds)** | **$(MB $T.working_set_bytes.last)** | **$(MB $T.private_working_set_bytes.last)** | **$(MB $T.shared_working_set_bytes.last)** | **$(MB $T.private_bytes_commit.last)** |")
$L.Add('')
$L.Add('Memory columns are the last sample. Over the window (MB, min / mean / max):')
$L.Add('')
$L.Add("- Private working set: $(MB $T.private_working_set_bytes.min) / $(MB $T.private_working_set_bytes.mean) / $(MB $T.private_working_set_bytes.max)")
$L.Add("- Working set: $(MB $T.working_set_bytes.min) / $(MB $T.working_set_bytes.mean) / $(MB $T.working_set_bytes.max)")
$L.Add("- CPU: $cpuS% of one core = $($T.cpu_percent_avg_all_cores)% of all $cores logical CPUs (Task Manager shows the latter)")
$L.Add('')
$L.Add('Working set double-counts shared DLL pages across processes; private working set is the closest to ' +
  'Task Manager''s "Memory" column. Processes that exit during the window keep only their observed CPU.')
$md = ($L -join "`n") + "`n"
Set-Content -Encoding UTF8 -Path "$base.md" -Value $md
Write-Output $md
Write-Host "measure-perf: wrote $base.md and $base.json"

if ($launched -and -not $KeepRunning) {
  # Stop the tree we started (children first).
  $ids = @(Get-Tree $rootPid | ForEach-Object { [int]$_.ProcessId })
  [array]::Reverse($ids)
  foreach ($id in $ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
}
