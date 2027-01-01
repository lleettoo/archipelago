<#
.SYNOPSIS
  Sample the eight 群島 cards through Win+D from a maximized, occluding app
  and back to precisely the original app. Default mode is passive.
.DESCRIPTION
  No titles, screenshots, names, HWNDs, PIDs, addresses or coordinates are
  written. Uses actual hit testing, measured time and the exact binary hash.
  ExerciseWinD injects two Win+D sequences only in explicitly controlled tests.
  It never forces another foreground app or changes window positions/settings.
.EXAMPLE
  .\tools\desktop-regression.ps1 -ExePath .\Dao.exe
.EXAMPLE
  .\tools\desktop-regression.ps1 -ExePath .\Dao.exe -ExerciseWinD -ConfirmControlledSession
#>
[CmdletBinding()]
param(
    [string]$ExePath=(Join-Path $PSScriptRoot '..\Dao.exe'),
    [ValidateRange(1,2147483647)][int]$ProcessId,
    [ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha256,
    [ValidateRange(10,120)][int]$WaitSeconds=40,
    [ValidateRange(10,100)][int]$PollMilliseconds=25,
    [ValidateRange(100,3000)][int]$MaxTransitionLatencyMs=1000,
    [ValidateRange(300,3000)][int]$StableHoldMilliseconds=500,
    [switch]$ExerciseWinD,
    [switch]$ConfirmControlledSession,
    [switch]$ProbeOnly,
    [string]$OutputDirectory=(Join-Path (Join-Path $PSScriptRoot '..\.build\desktop-regression') ([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ')))
)
$ErrorActionPreference='Stop'
if([Environment]::OSVersion.Platform-ne[PlatformID]::Win32NT){throw 'Windows required.'}
if($ExerciseWinD-and-not$ConfirmControlledSession){throw 'ExerciseWinD is for an isolated test session or approved live test; explicitly supply ConfirmControlledSession.'}
if($ExerciseWinD-and$ProbeOnly){throw 'ProbeOnly never injects input.'}
if(-not('ArchipelagoDesktopRegression.Native' -as [type])){
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
namespace ArchipelagoDesktopRegression {
  public class Observation {
    public IntPtr Foreground; public string Category="none";
    public bool ForegroundMaximized, OriginalForeground, OriginalMaximized, WorkspaceMatches, LayoutMatches;
    public int Windows, Visible, NonMinimized, CenterHit, Topmost, OccludedByOriginal;
    public string DpiHistogram="";
    internal Dictionary<IntPtr,Rect> Bounds=new Dictionary<IntPtr,Rect>();
    internal string Workspace;
  }
  [StructLayout(LayoutKind.Sequential)] public struct Point {public int X,Y; public Point(int x,int y){X=x;Y=y;}}
  [StructLayout(LayoutKind.Sequential)] public struct Rect {
    public int Left,Top,Right,Bottom;
    public string Fingerprint(){return Left+","+Top+","+Right+","+Bottom;}
  }
  [StructLayout(LayoutKind.Sequential)] public struct MonitorInfo {public int Size;public Rect Monitor,Work;public int Flags;}
  public static class Native {
    private delegate bool EnumProc(IntPtr h,IntPtr l);
    private delegate bool MonitorProc(IntPtr h,IntPtr dc,ref Rect r,IntPtr l);
    [DllImport("user32.dll")]private static extern bool EnumWindows(EnumProc f,IntPtr l);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]private static extern int GetClassName(IntPtr h,StringBuilder s,int n);
    [DllImport("user32.dll")]private static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
    [DllImport("user32.dll")]private static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")]private static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")]private static extern IntPtr GetDesktopWindow();
    [DllImport("user32.dll")]private static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")]private static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")]private static extern bool IsZoomed(IntPtr h);
    [DllImport("user32.dll")]public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")]private static extern bool GetWindowRect(IntPtr h,out Rect r);
    [DllImport("user32.dll")]private static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32.dll")]private static extern IntPtr GetAncestor(IntPtr h,uint flags);
    [DllImport("user32.dll",EntryPoint="GetWindowLongPtrW")]private static extern IntPtr GetWindowLongPtr(IntPtr h,int idx);
    [DllImport("user32.dll",EntryPoint="GetWindowLongW")]private static extern int GetWindowLong(IntPtr h,int idx);
    [DllImport("user32.dll")]private static extern IntPtr MonitorFromWindow(IntPtr h,uint flags);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]private static extern bool GetMonitorInfo(IntPtr h,ref MonitorInfo mi);
    [DllImport("user32.dll")]private static extern bool EnumDisplayMonitors(IntPtr dc,IntPtr clip,MonitorProc f,IntPtr l);
    [DllImport("user32.dll")]private static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")]private static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")]private static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll",SetLastError=true)]private static extern uint SendInput(uint count,Input[] inputs,int size);
    [StructLayout(LayoutKind.Sequential)]private struct MouseInput {public int dx,dy;public uint data,flags,time;public UIntPtr extra;}
    [StructLayout(LayoutKind.Sequential)]private struct KeyboardInput {public ushort vk,scan;public uint flags,time;public UIntPtr extra;}
    [StructLayout(LayoutKind.Sequential)]private struct HardwareInput {public uint msg; public ushort low,high;}
    [StructLayout(LayoutKind.Explicit)]private struct InputUnion {
      [FieldOffset(0)]public MouseInput mouse;[FieldOffset(0)]public KeyboardInput keyboard;[FieldOffset(0)]public HardwareInput hardware;
    }
    [StructLayout(LayoutKind.Sequential)]private struct Input {public uint type;public InputUnion u;}
    private static Input Key(ushort vk,uint flags){Input i=new Input();i.type=1;i.u.keyboard.vk=vk;i.u.keyboard.flags=flags;return i;}
    private static string ClassOf(IntPtr h){StringBuilder s=new StringBuilder(128);return GetClassName(h,s,s.Capacity)>0?s.ToString():"";}
    private static uint Owner(IntPtr h){uint p;GetWindowThreadProcessId(h,out p);return p;}
    private static IntPtr Root(IntPtr h){if(h==IntPtr.Zero)return h;IntPtr root=GetAncestor(h,2);return root==IntPtr.Zero?h:root;}
    private static long ExtStyle(IntPtr h){return IntPtr.Size==8?GetWindowLongPtr(h,-20).ToInt64():(long)GetWindowLong(h,-20);}
    private static IntPtr EnterDpi(){try{return SetThreadDpiAwarenessContext(new IntPtr(-4));}catch(EntryPointNotFoundException){return IntPtr.Zero;}}
    private static void LeaveDpi(IntPtr old){if(old!=IntPtr.Zero)SetThreadDpiAwarenessContext(old);}
    private static bool SameRect(Rect a,Rect b){return a.Left==b.Left&&a.Top==b.Top&&a.Right==b.Right&&a.Bottom==b.Bottom;}
    private static string Workspace(){
      List<string> values=new List<string>();
      EnumDisplayMonitors(IntPtr.Zero,IntPtr.Zero,delegate(IntPtr h,IntPtr dc,ref Rect r,IntPtr l){
        MonitorInfo m=new MonitorInfo();m.Size=Marshal.SizeOf(typeof(MonitorInfo));
        if(GetMonitorInfo(h,ref m))values.Add(m.Monitor.Fingerprint()+"/"+m.Work.Fingerprint()+"/"+m.Flags);return true;
      },IntPtr.Zero);
      values.Sort(StringComparer.Ordinal);return String.Join("|",values.ToArray());
    }
    private static bool IsSmoothDesktop(IntPtr h){
      Rect r;MonitorInfo m=new MonitorInfo();m.Size=Marshal.SizeOf(typeof(MonitorInfo));
      if(!GetWindowRect(h,out r)||!GetMonitorInfo(MonitorFromWindow(h,2),ref m)||!SameRect(r,m.Monitor))return false;
      uint p=Owner(h);bool tray=false;
      EnumWindows(delegate(IntPtr other,IntPtr l){if(Owner(other)==p&&ClassOf(other)=="Shell_TrayWnd"){tray=true;return false;}return true;},IntPtr.Zero);
      return tray;
    }
    private static string Category(IntPtr h,uint pid){
      if(h==IntPtr.Zero)return "none";
      string c=ClassOf(h); uint owner=Owner(h);
      if(owner==pid)return c=="Dao.Island"?"own_island":"own_other_window";
      if(h==GetDesktopWindow())return "shell_desktop";
      if(h==GetShellWindow())return "shell_progman";
      if((c=="Progman"||c=="WorkerW")&&owner!=0&&owner==Owner(GetShellWindow()))return c=="Progman"?"shell_progman":"shell_workerw";
      if(c=="SmoothShell"&&IsSmoothDesktop(h))return "shell_smooth";
      if((c=="Shell_TrayWnd"||c=="Shell_SecondaryTrayWnd")&&owner==Owner(GetShellWindow()))return "shell_taskbar";
      return "other_app";
    }
    public static bool IsDesktopCategory(string c){return c=="shell_desktop"||c=="shell_progman"||c=="shell_workerw"||c=="shell_smooth";}
    public static bool KeysClear(){for(int i=1;i<255;i++){if((GetAsyncKeyState(i)&0x8000)!=0)return false;}return true;}
    // Atomic sequence, only entered by the explicit guarded controlled-mode branch.
    public static bool ExerciseWinD(){
      if(!KeysClear())return false;
      Input[] e=new Input[]{Key(0x5B,1),Key(0x44,0),Key(0x44,2),Key(0x5B,3)};
      uint sent=SendInput((uint)e.Length,e,Marshal.SizeOf(typeof(Input)));
      if(sent>0&&sent<e.Length){Input[] release=new Input[]{Key(0x44,2),Key(0x5B,3)};SendInput((uint)release.Length,release,Marshal.SizeOf(typeof(Input)));}
      return sent==e.Length;
    }
    public static Observation Observe(uint pid,Observation baseline){
      Observation o=new Observation();IntPtr previous=EnterDpi();
      try{
        o.Foreground=Root(GetForegroundWindow());o.Category=Category(o.Foreground,pid);
        o.ForegroundMaximized=o.Foreground!=IntPtr.Zero&&IsZoomed(o.Foreground);
        IntPtr original=baseline==null?o.Foreground:baseline.Foreground;
        o.OriginalForeground=original!=IntPtr.Zero&&o.Foreground==original;
        o.OriginalMaximized=original!=IntPtr.Zero&&IsWindow(original)&&IsZoomed(original);
        o.Workspace=Workspace();
        o.WorkspaceMatches=baseline==null||(!String.IsNullOrEmpty(o.Workspace)&&o.Workspace==baseline.Workspace);
        SortedDictionary<uint,int> dp=new SortedDictionary<uint,int>();
        EnumWindows(delegate(IntPtr h,IntPtr l){
          if(Owner(h)!=pid||ClassOf(h)!="Dao.Island")return true;
          o.Windows++; bool visible=IsWindowVisible(h);if(visible)o.Visible++;
          if(visible&&!IsIconic(h))o.NonMinimized++;
          if((ExtStyle(h)&8)!=0)o.Topmost++;
          uint dpi=0;try{dpi=GetDpiForWindow(h);}catch(EntryPointNotFoundException){}
          if(dpi>0){if(!dp.ContainsKey(dpi))dp[dpi]=0;dp[dpi]++;}
          Rect r;if(!GetWindowRect(h,out r))return true;o.Bounds[h]=r;
          if(r.Right<=r.Left||r.Bottom<=r.Top)return true;
          IntPtr hit=WindowFromPoint(new Point(r.Left+(r.Right-r.Left)/2,r.Top+(r.Bottom-r.Top)/2));
          if(visible&&!IsIconic(h)&&Root(hit)==h)o.CenterHit++;
          if(original!=IntPtr.Zero&&Root(hit)==original)o.OccludedByOriginal++;
          return true;
        },IntPtr.Zero);
        List<string> d=new List<string>();foreach(KeyValuePair<uint,int> e in dp)d.Add(e.Key+":"+e.Value);o.DpiHistogram=String.Join(";",d.ToArray());
        o.LayoutMatches=baseline==null||o.Bounds.Count==baseline.Bounds.Count;
        if(baseline!=null&&o.LayoutMatches){foreach(KeyValuePair<IntPtr,Rect> e in baseline.Bounds){Rect now;if(!o.Bounds.TryGetValue(e.Key,out now)||!SameRect(now,e.Value)){o.LayoutMatches=false;break;}}}
        return o;
      }finally{LeaveDpi(previous);}
    }
  }
}
'@
}
$resolvedExe=(Resolve-Path -LiteralPath $ExePath).ProviderPath
function Test-TargetPath($p){try{return [string]::Equals($p.MainModule.FileName,$resolvedExe,[StringComparison]::OrdinalIgnoreCase)}catch{return $false}}
if($PSBoundParameters.ContainsKey('ProcessId')){
    $target=Get-Process -Id $ProcessId -ErrorAction Stop
    if(-not(Test-TargetPath $target)){throw 'PID does not belong to selected exact executable.'}
}else{
    $targets=@(Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($resolvedExe)) -ErrorAction SilentlyContinue|Where-Object{Test-TargetPath $_})
    if($targets.Count-ne 1){throw 'Start exactly one selected executable or pass its PID. Native probe compiled successfully.'}
    $target=$targets[0]
}
$targetId=$target.Id;$targetStart=$target.StartTime.ToUniversalTime().Ticks
$shaStart=(Get-FileHash -LiteralPath $resolvedExe -Algorithm SHA256).Hash.ToLowerInvariant()
if($ExpectedSha256-and$shaStart-ne$ExpectedSha256.ToLowerInvariant()){throw 'Executable SHA256 does not match the candidate.'}
$null=New-Item -ItemType Directory -Path $OutputDirectory -Force
$csvFile=Join-Path $OutputDirectory 'samples.csv';$jsonFile=Join-Path $OutputDirectory 'summary.json'
if((Test-Path -LiteralPath $csvFile)-or(Test-Path -LiteralPath $jsonFile)){throw 'Choose a new output directory; existing results are not overwritten.'}

$rows=New-Object 'System.Collections.Generic.List[object]'
$watch=[Diagnostics.Stopwatch]::StartNew()
$baseline=$null;$initialCandidate=$null;$initialSince=$null
$desktopSeenAt=$null;$desktopReadyAt=$null;$desktopStableSince=$null
$restoreSeenAt=$null;$restoreReadyAt=$null;$restoreStableSince=$null
$readyAt=$null;$inputEnterAt=$null;$inputRestoreAt=$null
$previousMs=$null;$previousPhase=$null
$stage='waiting_initial';$status='incomplete';$reason='timeout'
if($ProbeOnly){$stage='probe_only';$reason='probe_not_regression'}
$deadline=$WaitSeconds*1000;$nextProcessCheck=0
$initialInjected=$false;$restoreInjected=$false;$cleanupAttempted=$false
$actionLog=New-Object 'System.Collections.Generic.List[object]'
function Test-Identity {
    $p=Get-Process -Id $targetId -ErrorAction SilentlyContinue
    if(-not$p){return $false}
    try{return $p.StartTime.ToUniversalTime().Ticks-eq$targetStart-and(Test-TargetPath $p)}
    catch{return $false}finally{$p.Dispose()}
}
function Test-Initial($o){
    return $o.Category-eq'other_app'-and$o.ForegroundMaximized-and$o.Windows-eq8-and$o.Visible-eq8-and$o.NonMinimized-eq8-and$o.Topmost-eq0-and$o.CenterHit-eq0-and$o.OccludedByOriginal-eq8
}
function Test-DesktopReady($o){
    return [ArchipelagoDesktopRegression.Native]::IsDesktopCategory($o.Category)-and$o.Windows-eq8-and$o.Visible-eq8-and$o.NonMinimized-eq8-and$o.CenterHit-eq8-and$o.WorkspaceMatches-and$o.LayoutMatches
}
function Test-RestoreReady($o){
    return $o.Category-eq'other_app'-and$o.OriginalForeground-and$o.OriginalMaximized-and$o.Windows-eq8-and$o.Visible-eq8-and$o.NonMinimized-eq8-and$o.Topmost-eq0-and$o.CenterHit-eq0-and$o.OccludedByOriginal-eq8-and$o.WorkspaceMatches-and$o.LayoutMatches
}
function Invoke-ControlledWinD([string]$label,$expected){
    if(-not$ExerciseWinD){throw 'Internal guard: passive mode cannot inject.'}
    if(-not [ArchipelagoDesktopRegression.Native]::KeysClear()){return $false}
    Start-Sleep -Milliseconds 100
    if(-not [ArchipelagoDesktopRegression.Native]::KeysClear()){return $false}
    $o=[ArchipelagoDesktopRegression.Native]::Observe([uint32]$targetId,$baseline)
    if($expected-eq'initial' -and (-not$o.OriginalForeground -or -not(Test-Initial $o))){return $false}
    if($expected-eq'desktop' -and -not[ArchipelagoDesktopRegression.Native]::IsDesktopCategory($o.Category)){return $false}
    if(-not[ArchipelagoDesktopRegression.Native]::IsWindow($baseline.Foreground)){return $false}
    $ms=[math]::Round($watch.Elapsed.TotalMilliseconds,3)
    $ok=[ArchipelagoDesktopRegression.Native]::ExerciseWinD()
    $actionLog.Add([ordered]@{action=$label;elapsed_ms=$ms;sent=$ok})
    return $ok
}
if(!$ProbeOnly){Write-Output '等待前景：請最大化一個一般應用，確認八座掛件均被遮蔽。保持至少半秒，直到 READY_FOR_WIN_D。'}
try{
    while($true){
        $now=$watch.Elapsed.TotalMilliseconds
        if($now-ge$nextProcessCheck){
            if(-not(Test-Identity)){$reason='process_exited_or_replaced';break}
            $nextProcessCheck=$now+500
        }
        $o=[ArchipelagoDesktopRegression.Native]::Observe([uint32]$targetId,$baseline)
        $now=[math]::Round($watch.Elapsed.TotalMilliseconds,3)
        $row=[pscustomobject][ordered]@{
            sample=$rows.Count;elapsed_ms=$now;interval_ms=if($null-ne$previousMs){[math]::Round($now-$previousMs,3)}else{$null}
            stage=$stage;foreground_category=$o.Category;foreground_maximized=$o.ForegroundMaximized
            original_foreground=if($baseline){$o.OriginalForeground}else{$null}
            original_maximized=if($baseline){$o.OriginalMaximized}else{$null}
            widgets_enumerated=$o.Windows;widgets_ws_visible=$o.Visible;widgets_visible_non_minimized=$o.NonMinimized
            widgets_center_hit=$o.CenterHit;widgets_topmost=$o.Topmost
            widget_centers_hit_original_foreground=if($baseline){$o.OccludedByOriginal}else{$null}
            widget_centers_hit_current_foreground_before_baseline=if(!$baseline){$o.OccludedByOriginal}else{$null}
            workspace_matches_initial=if($baseline){$o.WorkspaceMatches}else{$null}
            widget_layout_matches_initial=if($baseline){$o.LayoutMatches}else{$null}
            widget_dpi_histogram=$o.DpiHistogram
        }
        $rows.Add($row);$previousMs=$now
        if($ProbeOnly){if($now-ge1500){$status='probe_only_not_regression';break}}
        elseif($stage-eq'waiting_initial'){
            if(Test-Initial $o){
                if($null-eq$initialCandidate-or$o.Foreground-ne$initialCandidate.Foreground){$initialCandidate=$o;$initialSince=$now}
                if($now-$initialSince-ge$StableHoldMilliseconds){
                    $baseline=$o;$readyAt=$now;$stage='waiting_desktop';$deadline=$now+$WaitSeconds*1000
                    Write-Output 'READY_FOR_WIN_D：現在可按一次 Win+D。看到 DESKTOP_READY 後再按一次。'
                }
            }else{$initialCandidate=$null;$initialSince=$null}
        }
        elseif($stage-eq'waiting_desktop'){
            if(-not$o.WorkspaceMatches-or-not$o.LayoutMatches){$reason='workspace_or_widget_layout_changed';break}
            if($ExerciseWinD-and-not$initialInjected){
                if(Invoke-ControlledWinD 'show_desktop' 'initial'){$initialInjected=$true;$inputEnterAt=$watch.Elapsed.TotalMilliseconds}
                else{$reason='keyboard_busy_or_initial_foreground_changed';break}
            }
            if([ArchipelagoDesktopRegression.Native]::IsDesktopCategory($o.Category)){
                $desktopSeenAt=$now;$stage='observing_desktop';$deadline=$now+$WaitSeconds*1000
                if(Test-DesktopReady $o){$desktopReadyAt=$now;$desktopStableSince=$now}
            }elseif($o.Category-eq'other_app'-and-not$o.OriginalForeground){$reason='unexpected_foreground_before_desktop';break}
        }
        elseif($stage-eq'observing_desktop'){
            if(-not$o.WorkspaceMatches-or-not$o.LayoutMatches){$reason='workspace_or_widget_layout_changed';break}
            if(Test-DesktopReady $o){
                if($null-eq$desktopReadyAt){$desktopReadyAt=$now}
                if($null-eq$desktopStableSince){$desktopStableSince=$now}
                if($now-$desktopStableSince-ge$StableHoldMilliseconds){
                    $stage='waiting_restore';$deadline=$now+$WaitSeconds*1000
                    Write-Output 'DESKTOP_READY：八座掛件已命中，現在可再次按 Win+D 還原原應用。'
                }
            }else{$desktopStableSince=$null}
            if($o.OriginalForeground){$reason='restored_before_stable_desktop';break}
            if($o.Category-eq'other_app'-and-not$o.OriginalForeground){$reason='unexpected_foreground_while_desktop';break}
        }
        elseif($stage-eq'waiting_restore'){
            if(-not$o.WorkspaceMatches-or-not$o.LayoutMatches){$reason='workspace_or_widget_layout_changed';break}
            if($ExerciseWinD-and-not$restoreInjected){
                if(Invoke-ControlledWinD 'restore_desktop' 'desktop'){$restoreInjected=$true;$inputRestoreAt=$watch.Elapsed.TotalMilliseconds}
                else{$reason='keyboard_busy_or_desktop_foreground_changed';break}
            }
            if($o.OriginalForeground){
                $restoreSeenAt=$now;$stage='observing_restore';$deadline=$now+$WaitSeconds*1000
                if(Test-RestoreReady $o){$restoreReadyAt=$now;$restoreStableSince=$now}
            }elseif($o.Category-eq'other_app'){$reason='restored_to_different_foreground';break}
            elseif([ArchipelagoDesktopRegression.Native]::IsDesktopCategory($o.Category)-and-not(Test-DesktopReady $o)){$reason='desktop_became_unstable_before_restore';break}
        }
        elseif($stage-eq'observing_restore'){
            if(-not$o.WorkspaceMatches-or-not$o.LayoutMatches){$reason='workspace_or_widget_layout_changed';break}
            if(Test-RestoreReady $o){
                if($null-eq$restoreReadyAt){$restoreReadyAt=$now}
                if($null-eq$restoreStableSince){$restoreStableSince=$now}
                if($now-$restoreStableSince-ge$StableHoldMilliseconds){
                    $status='passed'
                    $reason='all_conditions_observed'
                    if(($desktopStableSince-$desktopSeenAt)-gt$MaxTransitionLatencyMs-or($restoreStableSince-$restoreSeenAt)-gt$MaxTransitionLatencyMs){$status='failed';$reason='transition_latency_above_threshold'}
                    break
                }
            }else{$restoreStableSince=$null}
            if($o.Category-eq'other_app'-and-not$o.OriginalForeground){$reason='restored_to_different_foreground';break}
        }
        if($now-ge$deadline){$reason='timeout_'+$stage;break}
        Start-Sleep -Milliseconds $PollMilliseconds
    }
}catch{$reason='sampling_error';$status='incomplete';$errorType=$_.Exception.GetType().FullName}
finally{
    # Restore only if our controlled input opened desktop, the original still
    # exists, and the foreground remains verified desktop. Never force focus
    # or inject while an unrelated user window is foreground.
    $cleanupFinal=$null
    if($ExerciseWinD-and$initialInjected-and$baseline){
        try{
            $current=[ArchipelagoDesktopRegression.Native]::Observe([uint32]$targetId,$baseline)
            if(-not$current.OriginalForeground-and-not$restoreInjected-and[ArchipelagoDesktopRegression.Native]::IsDesktopCategory($current.Category)-and[ArchipelagoDesktopRegression.Native]::IsWindow($baseline.Foreground)){
                $cleanupAttempted=$true
                if(Invoke-ControlledWinD 'cleanup_restore' 'desktop'){Start-Sleep -Milliseconds 500}
                $current=[ArchipelagoDesktopRegression.Native]::Observe([uint32]$targetId,$baseline)
            }
            $cleanupFinal=$current.OriginalForeground
            if(-not$cleanupFinal-and$status-eq'passed'){$status='failed';$reason='foreground_not_restored_at_end'}
        }catch{$cleanupFinal=$false}
    }
    $shaEnd=$null
    try{$shaEnd=(Get-FileHash -LiteralPath $resolvedExe -Algorithm SHA256).Hash.ToLowerInvariant()}catch{}
    if($shaStart-ne$shaEnd-or-not(Test-Identity)){$status='incomplete';$reason='candidate_or_process_changed'}
    if($rows.Count){$rows|Export-Csv -LiteralPath $csvFile -NoTypeInformation -Encoding UTF8}
    $last=if($rows.Count){$rows[$rows.Count-1]}else{$null}
    $gaps=@($rows|Where-Object{$_.interval_ms-ne$null}|ForEach-Object{$_.interval_ms})
    $desktopRows=@($rows|Where-Object{[ArchipelagoDesktopRegression.Native]::IsDesktopCategory($_.foreground_category)-and$_.stage-ne'waiting_initial'})
    $restoreRows=@($rows|Where-Object{$_.original_foreground-and$_.stage-eq'observing_restore'})
    $sum=[ordered]@{
        schema_version=1;status=$status;reason=$reason;failure_type=$errorType
        mode=if($ProbeOnly){'read_only_probe'}elseif($ExerciseWinD){'controlled_keyboard'}else{'passive_user_driven'}
        binary_file_sha256_at_beginning=$shaStart;binary_file_sha256_at_end=$shaEnd
        sample_count=$rows.Count;requested_poll_delay_ms=$PollMilliseconds
        maximum_measured_sample_interval_ms=if($gaps.Count){($gaps|Measure-Object -Maximum).Maximum}else{$null}
        initial_condition_verified=[bool]$baseline;ready_for_win_d_elapsed_ms=$readyAt
        desktop_foreground_first_observed_ms=$desktopSeenAt;desktop_eight_center_hits_first_observed_ms=$desktopReadyAt
        desktop_first_hit_latency_ms=if($null-ne$desktopSeenAt-and$null-ne$desktopReadyAt){[math]::Round($desktopReadyAt-$desktopSeenAt,3)}else{$null}
        desktop_stable_since_ms=$desktopStableSince
        desktop_recovery_latency_ms=if($null-ne$desktopSeenAt-and$null-ne$desktopStableSince){[math]::Round($desktopStableSince-$desktopSeenAt,3)}else{$null}
        desktop_samples=$desktopRows.Count
        desktop_samples_with_fewer_than_eight_center_hits=@($desktopRows|Where-Object{$_.widgets_center_hit-lt8}).Count
        desktop_samples_all_centers_missing=@($desktopRows|Where-Object{$_.widgets_center_hit-eq0}).Count
        original_foreground_first_observed_again_ms=$restoreSeenAt
        original_covering_eight_and_all_demoted_first_observed_ms=$restoreReadyAt
        restore_first_demote_latency_ms=if($null-ne$restoreSeenAt-and$null-ne$restoreReadyAt){[math]::Round($restoreReadyAt-$restoreSeenAt,3)}else{$null}
        restore_stable_since_ms=$restoreStableSince
        restore_demote_latency_ms=if($null-ne$restoreSeenAt-and$null-ne$restoreStableSince){[math]::Round($restoreStableSince-$restoreSeenAt,3)}else{$null}
        restore_samples_with_any_topmost=@($restoreRows|Where-Object{$_.widgets_topmost-gt0}).Count
        restore_samples_with_widget_center_hit=@($restoreRows|Where-Object{$_.widgets_center_hit-gt0}).Count
        last_sample_original_foreground=if($last){$last.original_foreground}else{$null}
        last_sample_original_maximized=if($last){$last.original_maximized}else{$null}
        last_sample_widgets_topmost=if($last){$last.widgets_topmost}else{$null}
        last_sample_widgets_center_hit=if($last){$last.widgets_center_hit}else{$null}
        last_sample_workspace_matches_initial=if($last){$last.workspace_matches_initial}else{$null}
        last_sample_widget_layout_matches_initial=if($last){$last.widget_layout_matches_initial}else{$null}
        threshold_ms=$MaxTransitionLatencyMs;stable_hold_ms=$StableHoldMilliseconds
        controlled_input_actions=@($actionLog|ForEach-Object{$_});cleanup_attempted=$cleanupAttempted;controlled_final_exact_original_foreground=$cleanupFinal
        limitations=@(
          'Hit tests and WS_VISIBLE state are sampled at actual recorded intervals, not video/render measurements; missed intervals and sub-sample flicker remain possible.',
          'A passed passive run establishes observed foreground transitions, not provenance of a particular keystroke; the operator must actually use Win+D.',
          'The initial and restored window must be the identical original in-memory HWND, maximized, and covering all eight centers; no identifiers or coordinates are exported.',
          'WS_EX_TOPMOST is observed per island. Temporary promotion is permitted on the verified desktop only; all eight must demote and be occluded at restore.',
          'Monitor rectangles/work areas and per-widget HWND/rect layout are compared internally without exporting coordinates. No display settings or window geometry are changed by this tool.',
          'This runner never makes an unrelated window foreground; if input is busy, the operator switches unexpectedly, or controlled cleanup cannot restore the original, the result must not be reported as pass.'
        )
    }
    $sum|ConvertTo-Json -Depth 7|Set-Content -LiteralPath $jsonFile -Encoding UTF8
}
Write-Output ("Status: {0}; {1}; {2} samples; summary.json" -f $status,$reason,$rows.Count)
if($status-ne'passed' -and $status-ne'probe_only_not_regression'){exit 2}
