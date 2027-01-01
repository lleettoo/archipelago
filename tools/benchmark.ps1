<#
.SYNOPSIS
  Passive, anonymized performance sampler for the exact 群島 executable.
.DESCRIPTION
  Does not launch, close, click, move, enable, or otherwise control any app or
  change Windows display settings. Raw CSV and a JSON summary are written only
  into the selected output directory. Counts/summaries are sampled, not peaks.
.EXAMPLE
  .\tools\benchmark.ps1 -DurationSeconds 3600 -IntervalSeconds 5 -Scenario idle_visible -Phase warm -DeclaredEnabledWidgets 8
.EXAMPLE
  .\tools\benchmark.ps1 -ExePath "$env:LOCALAPPDATA\Programs\Archipelago\Dao.exe" -ProcessId 4321 -DurationSeconds 60 -Scenario high_dpi_visible -Phase warm
#>
[CmdletBinding()]
param(
    [string]$ExePath = (Join-Path $PSScriptRoot '..\Dao.exe'),
    [ValidateRange(1,2147483647)][int]$ProcessId,
    [ValidateRange(1,14400)][int]$DurationSeconds = 3600,
    [ValidateRange(1,60)][int]$IntervalSeconds = 5,
    [ValidateSet('smoke','idle_visible','busy_visible','foreground_covered','fullscreen_hidden','high_dpi_visible','transition')][string]$Scenario = 'smoke',
    [ValidateSet('cold','warm','unspecified')][string]$Phase = 'unspecified',
    [ValidateRange(0,8)][int]$DeclaredEnabledWidgets = 8,
    [string]$OutputDirectory = (Join-Path (Join-Path $PSScriptRoot '..\.build\benchmarks') ([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ')))
)
$ErrorActionPreference = 'Stop'
if ($IntervalSeconds -gt $DurationSeconds) { throw 'IntervalSeconds must not exceed DurationSeconds.' }
if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) { throw 'Windows required.' }

$resolvedExe = (Resolve-Path -LiteralPath $ExePath).ProviderPath
if (-not [IO.File]::Exists($resolvedExe)) { throw 'Executable file not found.' }
function Test-TargetPath($p) {
    try { return [string]::Equals($p.MainModule.FileName, $resolvedExe, [StringComparison]::OrdinalIgnoreCase) }
    catch { return $false }
}
if ($PSBoundParameters.ContainsKey('ProcessId')) {
    $target = Get-Process -Id $ProcessId -ErrorAction Stop
    if (-not (Test-TargetPath $target)) { throw 'PID does not belong to the exact selected executable.' }
} else {
    $candidate = @(Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($resolvedExe)) -ErrorAction SilentlyContinue | Where-Object { Test-TargetPath $_ })
    if ($candidate.Count -ne 1) { throw 'Start exactly one process from ExePath, or supply its PID explicitly.' }
    $target = $candidate[0]
}
$targetId = $target.Id
$targetStart = $target.StartTime.ToUniversalTime().Ticks
$binarySha256 = (Get-FileHash -LiteralPath $resolvedExe -Algorithm SHA256).Hash.ToLowerInvariant()

if (-not ('ArchipelagoBenchmark.Native' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
namespace ArchipelagoBenchmark {
  public sealed class Observation {
    public int Windows, Shown, NonMinimized, CenterHit, AnyInteriorHit, AllInteriorHit;
    public string DpiHistogram = "";
    public string Foreground = "unavailable";
    public bool ForegroundCoversMonitor;
  }
  public sealed class MonitorObservation {
    public int Width, Height, WorkWidth, WorkHeight, EffectiveDpiX, EffectiveDpiY;
  }
  public static class Native {
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X,Y; public Point(int x,int y){X=x;Y=y;} }
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left,Top,Right,Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct MonitorInfo { public int Size; public Rect Monitor,Work; public int Flags; }
    private delegate bool EnumProc(IntPtr h,IntPtr l);
    private delegate bool MonitorProc(IntPtr h,IntPtr dc,ref Rect r,IntPtr l);
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumProc f,IntPtr l);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr h,StringBuilder s,int n);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] private static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr h,out Rect r);
    [DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] private static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32.dll")] private static extern IntPtr MonitorFromWindow(IntPtr h,uint flags);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] private static extern bool GetMonitorInfo(IntPtr h,ref MonitorInfo mi);
    [DllImport("user32.dll")] private static extern bool EnumDisplayMonitors(IntPtr dc,IntPtr clip,MonitorProc f,IntPtr l);
    [DllImport("shcore.dll")] private static extern int GetDpiForMonitor(IntPtr h,int kind,out uint x,out uint y);
    [DllImport("user32.dll")] private static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] private static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll",SetLastError=true)] public static extern uint GetGuiResources(IntPtr h,uint kind);
    private static string ClassOf(IntPtr h) {
      StringBuilder s=new StringBuilder(128); return GetClassName(h,s,s.Capacity)>0?s.ToString():"";
    }
    private static IntPtr EnterDpiContext() { try { return SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch(EntryPointNotFoundException) { return IntPtr.Zero; } }
    private static void LeaveDpiContext(IntPtr old) { if(old!=IntPtr.Zero) SetThreadDpiAwarenessContext(old); }
    public static Observation Observe(uint pid) {
      Observation o=new Observation(); Dictionary<uint,int> dpi=new Dictionary<uint,int>();
      IntPtr old=EnterDpiContext();
      try {
        EnumWindows(delegate(IntPtr h,IntPtr l) {
          uint p; GetWindowThreadProcessId(h,out p);
          if(p!=pid || ClassOf(h)!="Dao.Island") return true;
          o.Windows++;
          uint dpiValue=0;
          try { dpiValue=GetDpiForWindow(h); } catch(EntryPointNotFoundException) {}
          if(dpiValue!=0){if(!dpi.ContainsKey(dpiValue))dpi.Add(dpiValue,0);dpi[dpiValue]++;}
          if(!IsWindowVisible(h))return true;
          o.Shown++;
          if(IsIconic(h))return true;
          o.NonMinimized++;
          Rect r; if(!GetWindowRect(h,out r))return true;
          int w=r.Right-r.Left,z=r.Bottom-r.Top;
          if(w<1 || z<1)return true;
          Point[] locations=new Point[]{
             new Point(r.Left+w/2,r.Top+z/2),
             new Point(r.Left+w/4,r.Top+z/2),
             new Point(r.Left+w*3/4,r.Top+z/2),
             new Point(r.Left+w/2,r.Top+z/4),
             new Point(r.Left+w/2,r.Top+z*3/4)
          };
          int hits=0;
          for(int i=0;i<locations.Length;i++) {
             if(WindowFromPoint(locations[i])==h) {hits++;if(i==0)o.CenterHit++;}
          }
          if(hits>0)o.AnyInteriorHit++;
          if(hits==locations.Length)o.AllInteriorHit++;
          return true;
        },IntPtr.Zero);
        o.DpiHistogram=String.Join(";",dpi.OrderBy(x=>x.Key).Select(x=>x.Key.ToString()+":"+x.Value.ToString()).ToArray());
        IntPtr fg=GetForegroundWindow(); uint fpid;
        if(fg==IntPtr.Zero) return o;
        GetWindowThreadProcessId(fg,out fpid); string fc=ClassOf(fg);
        if(fpid==pid)o.Foreground=fc=="Dao.Island"?"widget":"own_other_window";
        else if(fc=="Progman"||fc=="WorkerW"||fc=="Shell_TrayWnd"||fc=="SmoothShell")o.Foreground="desktop_or_shell";
        else o.Foreground="other_app";
        Rect fr; MonitorInfo mi=new MonitorInfo();mi.Size=Marshal.SizeOf(typeof(MonitorInfo));
        IntPtr hm=MonitorFromWindow(fg,2);
        if(GetWindowRect(fg,out fr)&&hm!=IntPtr.Zero&&GetMonitorInfo(hm,ref mi)) {
          o.ForegroundCoversMonitor=fr.Left<=mi.Monitor.Left+3&&fr.Top<=mi.Monitor.Top+3&&fr.Right>=mi.Monitor.Right-3&&fr.Bottom>=mi.Monitor.Bottom-3;
        }
        return o;
      } finally { LeaveDpiContext(old); }
    }
    public static MonitorObservation[] Monitors() {
      List<MonitorObservation> result=new List<MonitorObservation>(); IntPtr old=EnterDpiContext();
      try {
        EnumDisplayMonitors(IntPtr.Zero,IntPtr.Zero,delegate(IntPtr h,IntPtr dc,ref Rect r,IntPtr l) {
          MonitorInfo mi=new MonitorInfo();mi.Size=Marshal.SizeOf(typeof(MonitorInfo));
          if(!GetMonitorInfo(h,ref mi))return true;
          uint x=0,y=0;
          try { if(GetDpiForMonitor(h,0,out x,out y)!=0){x=0;y=0;} } catch(EntryPointNotFoundException) {}
          result.Add(new MonitorObservation{Width=mi.Monitor.Right-mi.Monitor.Left,Height=mi.Monitor.Bottom-mi.Monitor.Top,WorkWidth=mi.Work.Right-mi.Work.Left,WorkHeight=mi.Work.Bottom-mi.Work.Top,EffectiveDpiX=(int)x,EffectiveDpiY=(int)y});
          return true;
        },IntPtr.Zero);
        return result.OrderBy(x=>x.Width).ThenBy(x=>x.Height).ThenBy(x=>x.EffectiveDpiX).ToArray();
      } finally { LeaveDpiContext(old); }
    }
  }
}
'@
}
$windowsBuild = [ordered]@{}
try {
    $w = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
    $windowsBuild = [ordered]@{display_version=$w.DisplayVersion; build=$w.CurrentBuildNumber; revision=$w.UBR}
} catch { $windowsBuild = [ordered]@{release=[Environment]::OSVersion.Version.ToString()} }
$logicalCpu = [Environment]::ProcessorCount
$hardware = [ordered]@{
    logical_processors=$logicalCpu
    architecture=$env:PROCESSOR_ARCHITECTURE
    monitors_at_start=@([ArchipelagoBenchmark.Native]::Monitors() | ForEach-Object {
        [ordered]@{width_px=$_.Width;height_px=$_.Height;work_width_px=$_.WorkWidth;work_height_px=$_.WorkHeight;api_reported_effective_dpi_x=$_.EffectiveDpiX;api_reported_effective_dpi_y=$_.EffectiveDpiY}
    })
}
try {
    $ram = (Get-CimInstance -ClassName Win32_ComputerSystem -Property TotalPhysicalMemory -ErrorAction Stop).TotalPhysicalMemory
    if ($ram) { $hardware.total_ram_mib = [math]::Round($ram/1MB) }
} catch {}
$null = New-Item -ItemType Directory -Path $OutputDirectory -Force
$csvFile = Join-Path $OutputDirectory 'samples.csv'
$summaryFile = Join-Path $OutputDirectory 'summary.json'
if ((Test-Path -LiteralPath $csvFile) -or (Test-Path -LiteralPath $summaryFile)) { throw 'Output directory already contains benchmark results; choose a fresh one.' }

$rows = New-Object 'System.Collections.Generic.List[object]'
$watch = [Diagnostics.Stopwatch]::StartNew()
$prevElapsed = $null
$prevCPU = $null
$status = 'completed'
$failure = $null
$targetAgeAtFirst = $null
function New-Sample {
    $app = Get-Process -Id $targetId -ErrorAction SilentlyContinue
    if (-not $app) { $script:status='incomplete_process_exited'; return $null }
    try {
        if ($app.StartTime.ToUniversalTime().Ticks -ne $targetStart -or -not (Test-TargetPath $app)) {
            $script:status='incomplete_process_replaced'; return $null
        }
        $app.Refresh()
        $elapsed = $watch.Elapsed.TotalSeconds
        if ($null -eq $script:targetAgeAtFirst) { $script:targetAgeAtFirst=[math]::Round(([DateTime]::UtcNow-$app.StartTime.ToUniversalTime()).TotalSeconds,3) }
        $cpu = $app.TotalProcessorTime.TotalSeconds
        $dt = if ($null -eq $script:prevElapsed) { $null } else { $elapsed-$script:prevElapsed }
        $dc = if ($null -eq $script:prevCPU) { $null } else { $cpu-$script:prevCPU }
        if (($null -ne $dc) -and ($dc -lt 0)) { $script:status='incomplete_process_replaced'; return $null }
        $win = [ArchipelagoBenchmark.Native]::Observe([uint32]$targetId)
        $gdi = $null; $user = $null
        try {
            $gdi = [ArchipelagoBenchmark.Native]::GetGuiResources($app.Handle,0)
            $user = [ArchipelagoBenchmark.Native]::GetGuiResources($app.Handle,1)
        } catch {}
        $row = [pscustomobject][ordered]@{
            sample=$rows.Count
            elapsed_s=[math]::Round($elapsed,6)
            private_bytes=[int64]$app.PrivateMemorySize64
            working_set_bytes=[int64]$app.WorkingSet64
            cpu_total_s=[math]::Round($cpu,6)
            cpu_interval_s=if($null -ne $dt){[math]::Round($dt,6)}else{$null}
            cpu_delta_s=if($null -ne $dc){[math]::Round($dc,6)}else{$null}
            cpu_pct_one_logical_cpu=if($dt -gt 0){[math]::Round($dc/$dt*100,4)}else{$null}
            cpu_pct_machine_capacity=if($dt -gt 0){[math]::Round($dc/$dt*100/$logicalCpu,4)}else{$null}
            handles=[int]$app.HandleCount
            threads=[int]$app.Threads.Count
            gdi_objects=$gdi
            user_objects=$user
            widgets_enumerated=$win.Windows
            widgets_ws_visible=$win.Shown
            widgets_non_minimized=$win.NonMinimized
            widgets_center_hit=$win.CenterHit
            widgets_any_interior_hit=$win.AnyInteriorHit
            widgets_all_interior_hit=$win.AllInteriorHit
            widget_dpi_histogram=$win.DpiHistogram
            foreground_category=$win.Foreground
            foreground_covers_monitor=$win.ForegroundCoversMonitor
        }
        $script:prevElapsed=$elapsed
        $script:prevCPU=$cpu
        return $row
    } catch {
        if ($app.HasExited) { $script:status='incomplete_process_exited';return $null }
        throw
    } finally { $app.Dispose() }
}
function Summarize-Numeric([string]$name,[double]$unit=1) {
    $v = @($rows | ForEach-Object { $_.$name } | Where-Object { $null -ne $_ } | Sort-Object)
    if($v.Count -eq 0){return $null}
    $middle=[int][math]::Floor($v.Count/2)
    $md=if($v.Count%2){[double]$v[$middle]}else{([double]$v[$middle-1]+[double]$v[$middle])/2}
    $p95=[int][math]::Max(0,[math]::Ceiling($v.Count*0.95)-1)
    return [ordered]@{count=$v.Count;minimum=[math]::Round($v[0]/$unit,3);median=[math]::Round($md/$unit,3);p95_nearest_rank=[math]::Round($v[$p95]/$unit,3);sampled_maximum=[math]::Round($v[-1]/$unit,3)}
}
Write-Output ("Passive benchmark: {0}s; every {1}s; {2}" -f $DurationSeconds,$IntervalSeconds,$Scenario)
try {
    $next=0.0
    while($true){
        $wait=$next-$watch.Elapsed.TotalSeconds
        if($wait -gt 0){Start-Sleep -Milliseconds ([int][math]::Ceiling($wait*1000))}
        $row=New-Sample
        if($null -eq $row){break}
        $rows.Add($row)
        $row | Export-Csv -LiteralPath $csvFile -NoTypeInformation -Encoding UTF8 -Append
        if($row.elapsed_s -ge $DurationSeconds){break}
        # Maintain the sampling schedule; skip missed slots rather than emit a burst of synthetic observations.
        $next=[math]::Min($DurationSeconds,[math]::Max($next+$IntervalSeconds,([math]::Floor($watch.Elapsed.TotalSeconds/$IntervalSeconds)+1)*$IntervalSeconds))
    }
} catch {
    $status='incomplete_sampling_error'
    $failure=$_.Exception.GetType().FullName
} finally {
    if($rows.Count -eq 0) {
        # No raw measurements exist: leave an explicit summary rather than fabricated values.
        if($status -eq 'completed'){$status='incomplete_no_samples'}
    }
    $shaEnd=$null
    try {$shaEnd=(Get-FileHash -LiteralPath $resolvedExe -Algorithm SHA256).Hash.ToLowerInvariant()}catch{}
    if($status -eq 'completed' -and $shaEnd -ne $binarySha256){$status='incomplete_binary_changed'}
    $first=if($rows.Count){$rows[0]}else{$null}
    $last=if($rows.Count){$rows[$rows.Count-1]}else{$null}
    $cpuAvg=$null;$machineAvg=$null
    if($rows.Count -gt 1 -and $last.elapsed_s -gt $first.elapsed_s){
        $cpuAvg=[math]::Round(($last.cpu_total_s-$first.cpu_total_s)/($last.elapsed_s-$first.elapsed_s)*100,4);$machineAvg=[math]::Round($cpuAvg/$logicalCpu,4)
    }
    $summary=[ordered]@{
        schema_version=1
        status=$status
        failure_type=$failure
        binary_file_sha256_at_beginning=$binarySha256
        binary_file_sha256_at_end=$shaEnd
        protocol=[ordered]@{scenario_declared=$Scenario;phase_declared=$Phase;enabled_widgets_declared=$DeclaredEnabledWidgets;planned_duration_s=$DurationSeconds;requested_interval_s=$IntervalSeconds;process_age_at_first_sample_s=$targetAgeAtFirst;sample_count=$rows.Count;observed_span_s=if($rows.Count){[math]::Round($last.elapsed_s-$first.elapsed_s,3)}else{$null}}
        os=$windowsBuild
        hardware=$hardware
        statistics=[ordered]@{
            private_mib=Summarize-Numeric 'private_bytes' 1MB
            working_set_mib=Summarize-Numeric 'working_set_bytes' 1MB
            private_mb_decimal=Summarize-Numeric 'private_bytes' 1000000
            working_set_mb_decimal=Summarize-Numeric 'working_set_bytes' 1000000
            interval_s=Summarize-Numeric 'cpu_interval_s'
            cpu_pct_one_logical_cpu=Summarize-Numeric 'cpu_pct_one_logical_cpu'
            cpu_pct_machine_capacity=Summarize-Numeric 'cpu_pct_machine_capacity'
            handles=Summarize-Numeric 'handles'
            threads=Summarize-Numeric 'threads'
            gdi_objects=Summarize-Numeric 'gdi_objects'
            user_objects=Summarize-Numeric 'user_objects'
            widgets_enumerated=Summarize-Numeric 'widgets_enumerated'
            widgets_ws_visible=Summarize-Numeric 'widgets_ws_visible'
            widgets_non_minimized=Summarize-Numeric 'widgets_non_minimized'
            widgets_center_hit=Summarize-Numeric 'widgets_center_hit'
            widgets_any_interior_hit=Summarize-Numeric 'widgets_any_interior_hit'
            widgets_all_interior_hit=Summarize-Numeric 'widgets_all_interior_hit'
            weighted_cpu_pct_one_logical_cpu=$cpuAvg
            weighted_cpu_pct_machine_capacity=$machineAvg
            private_change_mib=if($rows.Count){[math]::Round(($last.private_bytes-$first.private_bytes)/1MB,3)}else{$null}
            ws_change_mib=if($rows.Count){[math]::Round(($last.working_set_bytes-$first.working_set_bytes)/1MB,3)}else{$null}
            handles_change=if($rows.Count){$last.handles-$first.handles}else{$null}
            all_declared_widgets_ws_visible_fraction=if($rows.Count){[math]::Round(@($rows | Where-Object {$_.widgets_ws_visible -eq $DeclaredEnabledWidgets}).Count/$rows.Count,4)}else{$null}
            all_declared_widgets_five_hits_fraction=if($rows.Count){[math]::Round(@($rows | Where-Object {$_.widgets_all_interior_hit -eq $DeclaredEnabledWidgets}).Count/$rows.Count,4)}else{$null}
        }
        observed_widget_dpi_histograms=@($rows | ForEach-Object {$_.widget_dpi_histogram} | Where-Object {$_} | Sort-Object -Unique)
        foreground_category_counts=@($rows | Group-Object foreground_category | ForEach-Object {[ordered]@{category=$_.Name;count=$_.Count}})
        limitations=@(
            'Scenario, phase and enabled count are operator declarations; window state and 5-point hit tests are observations, not proof of entire card exposure.',
            'WS_VISIBLE means Win32 visible style (may be covered). Five points test window hit-testing only, not rendering or opacity; overlapping cards, click-through areas and higher windows may reduce hits.',
            'Foreground monitor coverage is a geometry heuristic, not exclusive fullscreen detection.',
            'DPI histograms are measured by GetDpiForWindow on widget HWNDs; display DPI is GetDpiForMonitor under sampler thread DPI context and may differ by API awareness. No display settings are changed.',
            'CPU deltas are process CPU time per actual elapsed interval; one core is 100%, machine capacity divides by logical processors. No GPU metric.',
            'Private bytes are committed private memory, not physical RAM; working set includes resident shared pages; both sampled maxima can miss transient peaks.',
            'GDI/USER counts may be zero or null on API access failure. Data do not capture driver/service/DWM memory or child processes.',
            'No screen content, window titles, user names, machine serials, absolute executable paths, or screen coordinates are exported.',
            'This is passive observation, not a standardized workload generator or a memory guarantee.'
        )
    }
    $summary | ConvertTo-Json -Depth 9 | Set-Content -LiteralPath $summaryFile -Encoding UTF8
}
Write-Output ("Status: {0}; {1} samples; summary.json" -f $status,$rows.Count)
if($status -ne 'completed'){exit 2}
