using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Threading;
using System.Text;
using System.Windows.Forms;
using Microsoft.Win32;

namespace ArchipelagoSetup {
    static class Program {
        const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
        const string UninstallKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\Archipelago";
        const string Name = "Archipelago";
        const string Marker = ".archipelago-install";
        const string MarkerValue = "Archipelago installation v1";
        const string Product = "群島";
        static readonly string[] ExpectedPayload={
            "Dao.exe","LICENSE","design/fonts/manrope.ttf","design/fonts/manrope-OFL.txt",
            "design/fonts/notosanstc.ttf","design/fonts/notosanstc-OFL.txt",
            "design/icon-concepts/dao-icon-2.ico","NOTICE.txt","THIRD-PARTY-NOTICES.txt"
        };
        static readonly string Local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        static readonly string Programs = Path.Combine(Local, "Programs");
        static readonly string Installed = Path.Combine(Programs, "Archipelago");
        static readonly string Exe = Path.Combine(Installed, "Dao.exe");
        static readonly string Installer = Path.Combine(Installed, "Archipelago-Setup.exe");
        static readonly string Data = Path.Combine(Local, "DaoPrototype");
        static readonly string Link = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), Product + ".lnk");
        static readonly Assembly Assembly = Assembly.GetExecutingAssembly();
        static string Version { get { return Assembly.GetName().Version.ToString(3); } }
        static string Q(string value) { return "\"" + value + "\""; }
        static string StartCommand { get { return Q(Exe); } }
        static string Full(string path) { return Path.GetFullPath(path).TrimEnd(Path.DirectorySeparatorChar); }
        static bool Equal(string a,string b) { return String.Equals(Full(a),Full(b),StringComparison.OrdinalIgnoreCase); }
        static bool Under(string a,string b) { return Full(a).StartsWith(Full(b)+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase); }
        static void Assert(bool condition,string message) { if(!condition) throw new InvalidOperationException(message); }
        static string ResolveChild(string root,string relative) {
            Assert(!String.IsNullOrEmpty(relative) && !Path.IsPathRooted(relative) && !relative.Contains("\\") && !relative.Contains(":") && !relative.Split('/').Any(s => s=="." || s==".." || s=="" || s.EndsWith(".") || s.EndsWith(" ")), "發行檔案路徑不合法");
            string full = Path.GetFullPath(Path.Combine(root,relative.Replace('/',Path.DirectorySeparatorChar)));
            Assert(Under(full,root), "發行檔案超出安裝目錄");
            return full;
        }
        static void NoReparse(string path) {
            if(File.Exists(path)||Directory.Exists(path))
                Assert((File.GetAttributes(path)&FileAttributes.ReparsePoint)==0,"不支援重新解析點／連結："+path);
        }
        static void CheckTree(string root) {
            if(!Directory.Exists(root)) return;
            NoReparse(root);
            foreach(string item in Directory.EnumerateFileSystemEntries(root)) {
                NoReparse(item);
                if(Directory.Exists(item)) CheckTree(item);
            }
        }
        static void SafeDelete(string root,string parent) {
            Assert(Under(root,parent),"移除目錄超出允許範圍");
            if(Directory.Exists(root)){CheckTree(root);Directory.Delete(root,true);}
        }
        static void SafeDeleteInstall(string root) {
            Assert(Equal(root,Installed),"不允許移除其他程式");
            RequireMarker(root);
            CheckTree(root); SafeDelete(root,Programs);
        }
        static void RequireMarker(string root) {
            NoReparse(root);
            string marker=Path.Combine(root,Marker);
            NoReparse(marker);
            Assert(File.Exists(marker)&&File.ReadAllText(marker)==MarkerValue,"安裝資料夾已存在但不屬於群島；請勿覆寫");
        }
        static Dictionary<string,string> GetManifest() {
            var dict=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
            using(var sr=new StreamReader(Assembly.GetManifestResourceStream("PayloadManifest"),Encoding.UTF8)){
                string line;while((line=sr.ReadLine())!=null){
                    if(String.IsNullOrWhiteSpace(line)) continue;
                    Assert(line.Length>66&&line.Substring(64,2)=="  ","發行清單格式錯誤");
                    string hash=line.Substring(0,64),name=line.Substring(66);
                    Assert(hash.All(Uri.IsHexDigit)&&!dict.ContainsKey(name),"發行清單內容錯誤");
                    dict.Add(name,hash.ToLowerInvariant());
                }
            }
            Assert(dict.Count==ExpectedPayload.Length&&ExpectedPayload.All(dict.ContainsKey),"發行清單與公開素材白名單不符");
            return dict;
        }
        static string Hash(string path) {
            using(var sha=SHA256.Create()) using(var fs=File.OpenRead(path)) return BitConverter.ToString(sha.ComputeHash(fs)).Replace("-","").ToLowerInvariant();
        }
        static void Extract(string target) {
            Assert(!Directory.Exists(target)&&!File.Exists(target),"暫存目錄已存在");
            Directory.CreateDirectory(target);
            var expected=GetManifest(); var seen=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            using(var stream=Assembly.GetManifestResourceStream("PayloadZip"))
            using(var zip=new ZipArchive(stream,ZipArchiveMode.Read,false)){
                long sum=0;
                foreach(var entry in zip.Entries){
                    string path=ResolveChild(target,entry.FullName);string hash;
                    Assert(expected.TryGetValue(entry.FullName,out hash)&&seen.Add(entry.FullName),"發行封包含未列入清單或重複的檔案");
                    sum=checked(sum+entry.Length);Assert(sum<=128L*1024*1024,"發行封包過大");
                    Directory.CreateDirectory(Path.GetDirectoryName(path));
                    using(var input=entry.Open())using(var output=new FileStream(path,FileMode.CreateNew,FileAccess.Write,FileShare.None)){input.CopyTo(output);}
                    Assert(Hash(path)==hash,"檔案雜湊不符合："+entry.FullName);
                }
            }
            Assert(seen.Count==expected.Count,"發行封包缺少檔案");
            File.WriteAllText(Path.Combine(target,Marker),MarkerValue,new UTF8Encoding(false));
        }
        sealed class RegValue {
            public object Value; public RegistryValueKind Kind;
        }
        static RegValue ReadValue(RegistryKey key,string name) {
            if(key==null||!key.GetValueNames().Contains(name,StringComparer.OrdinalIgnoreCase))return null;
            return new RegValue{Value=key.GetValue(name,null,RegistryValueOptions.DoNotExpandEnvironmentNames),Kind=key.GetValueKind(name)};
        }
        static RegValue ReadRun() {using(var key=Registry.CurrentUser.OpenSubKey(RunKey))return ReadValue(key,Name);}
        static bool OwnRun(RegValue r) {return r!=null&&r.Kind==RegistryValueKind.String&&String.Equals(r.Value as string,StartCommand,StringComparison.OrdinalIgnoreCase);}
        static bool StartupEnabled() {return OwnRun(ReadRun());}
        static void SetStartup(bool on) {
            var current=ReadRun();
            if(on) {
                Assert(current==null||OwnRun(current),"另一份群島已設定開機啟動，請先關閉該版本的開機啟動。");
                using(var key=Registry.CurrentUser.CreateSubKey(RunKey))key.SetValue(Name,StartCommand,RegistryValueKind.String);
            }else if(OwnRun(current))using(var key=Registry.CurrentUser.OpenSubKey(RunKey,true))if(key!=null)key.DeleteValue(Name,false);
        }
        static void RestoreRun(RegValue prior) {
            if(prior==null){using(var key=Registry.CurrentUser.OpenSubKey(RunKey,true))if(key!=null)key.DeleteValue(Name,false);}
            else using(var key=Registry.CurrentUser.CreateSubKey(RunKey))key.SetValue(Name,prior.Value,prior.Kind);
        }
        static void Exclusive(Action operation) {
            // Installer and uninstaller share the current user's global mutex across sessions.
            // If it cannot be acquired, fail closed rather than racing a second operation.
            string sid;using(var identity=WindowsIdentity.GetCurrent())sid=identity.User.Value;
            using(var mutex=new Mutex(false,@"Global\Archipelago.Setup.v1."+sid)){
                bool acquired=false;
                try{
                    try{acquired=mutex.WaitOne(0);}catch(AbandonedMutexException){acquired=true;}
                    Assert(acquired,"另一個群島安裝或移除程式正在執行，請稍後再試。");
                    operation();
                }finally{if(acquired)mutex.ReleaseMutex();}
            }
        }
        static bool IsInstalledProcess(Process p) {
            try { return Equal(p.MainModule.FileName,Exe); }
            catch { return false; }
        }
        delegate bool EnumCallback(IntPtr hwnd,IntPtr data);
        [DllImport("user32.dll")] static extern bool EnumWindows(EnumCallback callback,IntPtr data);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
        [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd,StringBuilder buffer,int length);
        [DllImport("user32.dll",SetLastError=true)] static extern bool PostMessage(IntPtr hwnd,uint msg,IntPtr wparam,IntPtr lparam);
        static bool StopInstalled() {
            bool wasRunning=false;
            foreach(var p in Process.GetProcessesByName("Dao")){
                using(p){
                    if(!IsInstalledProcess(p)) continue; wasRunning=true;
                    int pid=p.Id;bool posted=false;
                    EnumWindows(delegate(IntPtr hwnd,IntPtr unused){
                        uint owner;GetWindowThreadProcessId(hwnd,out owner);
                        if(owner==(uint)pid){
                            var cls=new StringBuilder(128);GetClassName(hwnd,cls,cls.Capacity);
                            if(cls.ToString()=="Dao.Island"){
                                posted=PostMessage(hwnd,0x0010,IntPtr.Zero,IntPtr.Zero);
                                return !posted;
                            }
                        }return true;
                    },IntPtr.Zero);
                    if(!posted)p.CloseMainWindow();
                    if(!p.WaitForExit(10000))throw new InvalidOperationException("群島仍在運行，請從通知區選單結束群島後再試。");
                }
            }
            return wasRunning;
        }
        static void NoPortableRunning() {
            foreach(var p in Process.GetProcessesByName("Dao"))using(p){if(!IsInstalledProcess(p))throw new InvalidOperationException("偵測到另一個可攜式群島正在執行。請先結束該程式，再從開始功能表啟動新版本。");}
        }
        sealed class RegSnapshot {
            public readonly Dictionary<string,RegValue> Values=new Dictionary<string,RegValue>(StringComparer.OrdinalIgnoreCase);
            public readonly Dictionary<string,RegSnapshot> Children=new Dictionary<string,RegSnapshot>(StringComparer.OrdinalIgnoreCase);
        }
        static RegSnapshot Capture(RegistryKey key) {
            if(key==null)return null;
            var snap=new RegSnapshot();
            foreach(var name in key.GetValueNames())snap.Values.Add(name,ReadValue(key,name));
            foreach(var name in key.GetSubKeyNames())using(var child=key.OpenSubKey(name))snap.Children.Add(name,Capture(child));
            return snap;
        }
        static RegSnapshot CaptureUninstall() {using(var key=Registry.CurrentUser.OpenSubKey(UninstallKey))return Capture(key);}
        static void Restore(RegistryKey key,RegSnapshot snap) {
            foreach(var pair in snap.Values)key.SetValue(pair.Key,pair.Value.Value,pair.Value.Kind);
            foreach(var pair in snap.Children)using(var child=key.CreateSubKey(pair.Key))Restore(child,pair.Value);
        }
        static void RestoreUninstall(RegSnapshot old) {
            Registry.CurrentUser.DeleteSubKeyTree(UninstallKey,false);
            if(old!=null)using(var key=Registry.CurrentUser.CreateSubKey(UninstallKey))Restore(key,old);
        }
        static bool OwnUninstall(RegSnapshot snap) {
            if(snap==null)return false;
            RegValue location,command;
            if(!snap.Values.TryGetValue("InstallLocation",out location)||!snap.Values.TryGetValue("UninstallString",out command))return false;
            try{return location.Value is string&&Equal((string)location.Value,Installed)&&String.Equals(command.Value as string,Q(Installer)+" --uninstall",StringComparison.OrdinalIgnoreCase);}
            catch{return false;}
        }
        static void RestoreRegistration(RegSnapshot old,RegValue oldRun,byte[] oldLink,bool uninstallTouched,bool runTouched,bool linkTouched) {
            var errors=new List<Exception>();
            if(uninstallTouched)try{RestoreUninstall(old);}catch(Exception ex){errors.Add(ex);}
            if(runTouched)try{RestoreRun(oldRun);}catch(Exception ex){errors.Add(ex);}
            if(linkTouched)try{
                if(oldLink==null){if(File.Exists(Link))File.Delete(Link);}else File.WriteAllBytes(Link,oldLink);
            }catch(Exception ex){errors.Add(ex);}
            if(errors.Count>0)throw new AggregateException("登錄或捷徑未能完整回復",errors);
        }
        static void RegisterUninstall() {
            using(var key=Registry.CurrentUser.CreateSubKey(UninstallKey)){
                key.SetValue("DisplayName",Product);
                key.SetValue("DisplayVersion",Version);
                key.SetValue("InstallLocation",Installed);
                key.SetValue("DisplayIcon",Path.Combine(Installed,@"design\icon-concepts\dao-icon-2.ico"));
                key.SetValue("UninstallString",Q(Installer)+" --uninstall");
                key.SetValue("NoModify",1,RegistryValueKind.DWord);
                key.SetValue("NoRepair",1,RegistryValueKind.DWord);
            }
        }
        static bool OwnShortcut() {
            if(!File.Exists(Link))return false;
            NoReparse(Link);
            Type type=Type.GetTypeFromProgID("WScript.Shell");
            Assert(type!=null,"無法確認開始功能表捷徑");
            object shell=Activator.CreateInstance(type);object link=null;
            try{
                link=type.InvokeMember("CreateShortcut",BindingFlags.InvokeMethod,null,shell,new object[]{Link});
                string path=link.GetType().InvokeMember("TargetPath",BindingFlags.GetProperty,null,link,new object[]{}) as string;
                return !String.IsNullOrEmpty(path)&&Path.IsPathRooted(path)&&Equal(path,Exe);
            }finally{if(link!=null&&Marshal.IsComObject(link))Marshal.FinalReleaseComObject(link);if(Marshal.IsComObject(shell))Marshal.FinalReleaseComObject(shell);}
        }
        static void CreateShortcut() {
            Assert(!File.Exists(Link)||OwnShortcut(),"同名開始功能表捷徑不屬於群島，請先確認它的來源。");
            Directory.CreateDirectory(Path.GetDirectoryName(Link));
            Type type=Type.GetTypeFromProgID("WScript.Shell");
            Assert(type!=null,"無法建立開始功能表捷徑");
            object shell=Activator.CreateInstance(type);object link=null;
            try {
                link=type.InvokeMember("CreateShortcut",BindingFlags.InvokeMethod,null,shell,new object[]{Link});
                Type t=link.GetType();
                t.InvokeMember("TargetPath",BindingFlags.SetProperty,null,link,new object[]{Exe});
                t.InvokeMember("WorkingDirectory",BindingFlags.SetProperty,null,link,new object[]{Installed});
                t.InvokeMember("IconLocation",BindingFlags.SetProperty,null,link,new object[]{Path.Combine(Installed,@"design\icon-concepts\dao-icon-2.ico")+",0"});
                t.InvokeMember("Description",BindingFlags.SetProperty,null,link,new object[]{Product+" 桌面掛件"});
                t.InvokeMember("Save",BindingFlags.InvokeMethod,null,link,new object[]{});
            }finally{if(link!=null&&Marshal.IsComObject(link))Marshal.FinalReleaseComObject(link);if(Marshal.IsComObject(shell))Marshal.FinalReleaseComObject(shell);}
        }
        static void StartApp() {
            NoPortableRunning();
            Process.Start(new ProcessStartInfo(Exe){WorkingDirectory=Installed,UseShellExecute=true});
        }
        static void Install(bool startup,bool launch,bool update) {
            Assert(!Under(Assembly.Location,Installed),"請使用新下載的安裝程式更新，不要直接執行安裝目錄內的移除程式。");
            Directory.CreateDirectory(Programs);NoReparse(Programs);
            bool had=Directory.Exists(Installed);
            if(had){RequireMarker(Installed);CheckTree(Installed);}
            if(update)Assert(had,"找不到已安裝的群島，請使用一般安裝。");
            string nonce=Guid.NewGuid().ToString("N");string temp=Path.Combine(Programs,".Archipelago-stage-"+nonce);string backup=Path.Combine(Programs,".Archipelago-backup-"+nonce);
            bool swapped=false,backed=false,wasRunning=false,uninstallTouched=false,runTouched=false,linkTouched=false;
            var old=CaptureUninstall();var oldRun=ReadRun();
            Assert(old==null||OwnUninstall(old),"已存在同名移除登錄，請先確認它的來源。");
            bool ownLink=OwnShortcut();
            Assert(!File.Exists(Link)||ownLink,"已存在同名開始功能表捷徑，請先確認它的來源。");
            byte[] oldLink=ownLink?File.ReadAllBytes(Link):null;
            if(!had||startup)Assert(oldRun==null||OwnRun(oldRun),"另一份群島已設定開機啟動，請先關閉該版本的開機啟動。");
            try{
                Extract(temp);
                File.Copy(Assembly.Location,Path.Combine(temp,"Archipelago-Setup.exe"));
                // Cancel or an extraction failure cannot stop the currently running app.
                // Only close the installed copy, never a portable instance/other applications.
                if(had)wasRunning=StopInstalled();
                if(had){Directory.Move(Installed,backup);backed=true;}
                Directory.Move(temp,Installed);swapped=true;
                uninstallTouched=true;RegisterUninstall();
                if(startup||OwnRun(oldRun)){runTouched=true;SetStartup(startup);}
                linkTouched=true;CreateShortcut();
            }catch{
                var rollbackErrors=new List<Exception>();
                try{if(swapped)SafeDelete(Installed,Programs);if(backed&&Directory.Exists(backup))Directory.Move(backup,Installed);}
                catch(Exception rollback){rollbackErrors.Add(rollback);}
                try{RestoreRegistration(old,oldRun,oldLink,uninstallTouched,runTouched,linkTouched);}
                catch(Exception rollback){rollbackErrors.Add(rollback);}
                if(wasRunning&&File.Exists(Exe))try{StartApp();}catch{}
                if(rollbackErrors.Count>0)throw new AggregateException("安裝失敗，回復舊版時也發生錯誤。請保留原始安裝資料夾。",rollbackErrors);
                throw;
            }finally{if(Directory.Exists(temp))SafeDelete(temp,Programs);}
            if(backed&&Directory.Exists(backup)){
                try{SafeDelete(backup,Programs);}catch(Exception ex){MessageBox.Show("更新已成功，但舊版備份無法移除："+backup+"\r\n"+ex.Message,Product);}
            }
            if(launch||wasRunning)try{StartApp();}catch(Exception ex){MessageBox.Show("安裝已完成，但無法啟動群島："+ex.Message,Product);}
        }
        static void RetireDirectory(string active,string quarantine,Action commit,Action rollback) {
            // Rename is the reversible boundary; no file is deleted until registration succeeds.
            Assert(!Directory.Exists(quarantine)&&!File.Exists(quarantine),"暫存移除目錄已存在");
            Directory.Move(active,quarantine);
            try{commit();}
            catch{
                var rollbackErrors=new List<Exception>();
                try{Directory.Move(quarantine,active);}catch(Exception ex){rollbackErrors.Add(ex);}
                try{rollback();}catch(Exception ex){rollbackErrors.Add(ex);}
                if(rollbackErrors.Count>0)throw new AggregateException("移除失敗，無法完整回復原始安裝；請保留暫存目錄。",rollbackErrors);
                throw;
            }
        }
        static string Remove(bool removeData) {
            NoReparse(Programs);RequireMarker(Installed);CheckTree(Installed);
            if(removeData){NoPortableRunning();if(Directory.Exists(Data))CheckTree(Data);}
            var old=CaptureUninstall();var oldRun=ReadRun();
            bool ownKey=OwnUninstall(old),ownLink=OwnShortcut();
            byte[] oldLink=ownLink?File.ReadAllBytes(Link):null;
            bool uninstallTouched=false,runTouched=false,linkTouched=false;
            bool wasRunning=StopInstalled();
            string quarantine=Path.Combine(Programs,".Archipelago-retired-"+Guid.NewGuid().ToString("N"));
            try {
                RetireDirectory(Installed,quarantine,delegate{
                    if(OwnRun(oldRun)){runTouched=true;SetStartup(false);}
                    if(ownKey){uninstallTouched=true;Registry.CurrentUser.DeleteSubKeyTree(UninstallKey,false);}
                    if(ownLink){linkTouched=true;File.Delete(Link);}
                },delegate{RestoreRegistration(old,oldRun,oldLink,uninstallTouched,runTouched,linkTouched);});
            }catch{if(wasRunning&&File.Exists(Exe))try{StartApp();}catch{}throw;}
            // The uninstaller runs from a temporary copy. Once registration commits, remove only
            // the marked folder that was just quarantined. Report partial cleanup honestly.
            var warnings=new List<string>();
            try{RequireMarker(quarantine);SafeDelete(quarantine,Programs);}
            catch(Exception ex){warnings.Add("安裝檔未能完全清理："+quarantine+"\r\n"+ex.Message);}
            if(removeData&&Directory.Exists(Data))try{SafeDelete(Data,Local);}
            catch(Exception ex){warnings.Add("個人設定未能完全清理："+Data+"\r\n"+ex.Message);}
            return warnings.Count==0?null:"群島已解除安裝，但尚有殘留檔案，請勿視為完整清除。\r\n"+String.Join("\r\n",warnings.ToArray());
        }
        static void LaunchTemporaryUninstaller() {
            RequireMarker(Installed);
            Assert(Equal(Assembly.Location,Installer),"請從 Windows 設定中的已安裝的應用程式移除群島");
            string temp=Path.Combine(Path.GetTempPath(),"Archipelago-remove-"+Guid.NewGuid().ToString("N")+".exe");
            File.Copy(Assembly.Location,temp);
            Process.Start(new ProcessStartInfo(temp,"--remove "+Process.GetCurrentProcess().Id){UseShellExecute=true});
        }
        static bool IsTemporaryUninstaller(string file) {
            string name=Path.GetFileName(file);
            if(!Equal(Path.GetDirectoryName(file),Path.GetTempPath())||!name.StartsWith("Archipelago-remove-",StringComparison.Ordinal)||name.Length!="Archipelago-remove-".Length+32+4||!name.EndsWith(".exe",StringComparison.OrdinalIgnoreCase))return false;
            Guid nonce;return Guid.TryParseExact(name.Substring("Archipelago-remove-".Length,32),"N",out nonce);
        }
        static void CleanupSelf() {
            // Only delete this unique temporary uninstaller. Pass path through environment
            // variables rather than interpolating paths into a shell command.
            string file=Assembly.Location;if(!IsTemporaryUninstaller(file))return;
            string script="$p=$env:ARCHIPELAGO_TEMP_FILE;$pidToWait=[int]$env:ARCHIPELAGO_TEMP_PID;try{Wait-Process -Id $pidToWait -Timeout 30 -ErrorAction SilentlyContinue}catch{};if([IO.Path]::GetFileName($p) -match '^Archipelago-remove-[0-9a-f]{32}\\.exe$' -and [IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($p)).TrimEnd('\\') -eq [IO.Path]::GetTempPath().TrimEnd('\\')){Remove-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue}";
            try{
                var psi=new ProcessStartInfo(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System),@"WindowsPowerShell\v1.0\powershell.exe"),"-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand "+Convert.ToBase64String(Encoding.Unicode.GetBytes(script))){UseShellExecute=false,CreateNoWindow=true,WindowStyle=ProcessWindowStyle.Hidden};
                psi.EnvironmentVariables["ARCHIPELAGO_TEMP_FILE"]=file;
                psi.EnvironmentVariables["ARCHIPELAGO_TEMP_PID"]=Process.GetCurrentProcess().Id.ToString();
                Process.Start(psi);
            }catch{}
        }
        static int SelfTest() {
            string root=Path.Combine(Path.GetTempPath(),"Archipelago-setup-test-"+Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(root);
            try{
                string first=Path.Combine(root,"staging");
                Extract(first);RequireMarker(first);CheckTree(first);
                foreach(var pair in GetManifest())Assert(Hash(ResolveChild(first,pair.Key))==pair.Value,"雜湊驗證失敗");
                bool rejected=false;try{ResolveChild(first,"../outside.exe");}catch{rejected=true;}Assert(rejected,"未拒絕路徑穿越");
                string active=Path.Combine(root,"active");Directory.Move(first,active);
                string fresh=Path.Combine(root,"fresh"),backup=Path.Combine(root,"backup");Extract(fresh);
                Directory.Move(active,backup);Directory.Move(fresh,active);RequireMarker(active);
                SafeDelete(active,root);Directory.Move(backup,active);RequireMarker(active);
                string retired=Path.Combine(root,"retired");
                bool simulatedRollback=false,rolledBack=false;
                try{RetireDirectory(active,retired,delegate{throw new InvalidOperationException("simulated registration failure");},delegate{rolledBack=true;});}
                catch(InvalidOperationException){simulatedRollback=true;}
                Assert(simulatedRollback&&rolledBack&&Directory.Exists(active)&&!Directory.Exists(retired),"移除交易未回復");
                RequireMarker(active);
                RetireDirectory(active,retired,delegate{},delegate{throw new InvalidOperationException("unexpected rollback");});
                Assert(!Directory.Exists(active)&&Directory.Exists(retired),"移除交易未完成");
                SafeDelete(retired,root);
                return 0;
            }finally{SafeDelete(root,Path.GetTempPath());}
        }
        static bool ConfirmRemove(bool removeData) {
            if(!removeData)return true;
            return MessageBox.Show("你選擇了同時清除個人設定、頭像及快取，此操作無法復原。確定要清除嗎？",Product+" 移除",MessageBoxButtons.YesNo,MessageBoxIcon.Warning)==DialogResult.Yes;
        }
        static DialogResult ShowUi(bool remove,bool update) {
            Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
            using(var form=new Form()){
                form.Text=Product+(remove?" · 移除":update?" · 更新":" · 安裝");
                form.ClientSize=new Size(500,350);form.FormBorderStyle=FormBorderStyle.FixedDialog;form.MaximizeBox=false;form.MinimizeBox=false;form.StartPosition=FormStartPosition.CenterScreen;
                form.BackColor=Color.FromArgb(245,248,249);form.ForeColor=Color.FromArgb(29,55,64);form.Font=new Font("Microsoft JhengHei UI",10F);form.AutoScaleMode=AutoScaleMode.Font;
                var heading=new Label(){Text=remove?"移除群島":update?"更新群島":"歡迎來到群島",Font=new Font("Microsoft JhengHei UI",22F,FontStyle.Bold),Location=new Point(24,22),Size=new Size(450,48)};
                var info=new Label(){Text=remove?"群島將從這台電腦移除，並刪除自動啟動及開始功能表捷徑。個人設定預設保留。":"群島 "+Version+" · Windows x64\r\n安裝於目前使用者的資料夾，不需要系統管理員權限。",Location=new Point(26,82),Size=new Size(445,70)};
                var location=new Label(){Text=remove?"移除位置："+Installed:"安裝位置："+Installed,Location=new Point(26,152),Size=new Size(445,44),ForeColor=Color.FromArgb(66,92,101)};
                var check=new CheckBox(){Text=remove?"也刪除個人設定與快取（不可復原）":"登入 Windows 時自動啟動群島",Checked=!remove&&StartupEnabled(),Location=new Point(26,202),Size=new Size(445,34)};
                var launch=new CheckBox(){Text="完成後啟動群島",Checked=true,Location=new Point(26,237),Size=new Size(445,30),Visible=!remove};
                var go=new Button(){Text=remove?"移除":update?"更新":"安裝",Location=new Point(338,277),Size=new Size(136,44),BackColor=Color.FromArgb(31,113,107),ForeColor=Color.White,FlatStyle=FlatStyle.Flat};
                var cancel=new Button(){Text="取消",Location=new Point(198,277),Size=new Size(126,44),DialogResult=DialogResult.Cancel};
                form.Controls.AddRange(new Control[]{heading,info,location,check,launch,go,cancel});form.AcceptButton=go;form.CancelButton=cancel;
                go.Click+=delegate{
                    if(remove&&!ConfirmRemove(check.Checked))return;
                    go.Enabled=false;cancel.Enabled=false;check.Enabled=false;launch.Enabled=false;form.UseWaitCursor=true;
                    try{
                        string warning=null;
                        Exclusive(delegate{if(remove)warning=Remove(check.Checked);else Install(check.Checked,launch.Checked,update);});
                        MessageBox.Show(warning??(remove?"群島已移除。":update?"群島已更新。":"群島安裝完成！"),Product,MessageBoxButtons.OK,warning==null?MessageBoxIcon.Information:MessageBoxIcon.Warning);
                        form.DialogResult=DialogResult.OK;form.Close();
                    }catch(Exception ex){MessageBox.Show(ex.Message,Product,MessageBoxButtons.OK,MessageBoxIcon.Error);go.Enabled=true;cancel.Enabled=true;check.Enabled=true;launch.Enabled=true;form.UseWaitCursor=false;}
                };
                return form.ShowDialog();
            }
        }
        [STAThread] static int Main(string[] args) {
            bool cleanup=false;
            try{
                if(args.Length==1&&args[0]=="--self-test")return SelfTest();
                if(args.Length==1&&args[0]=="--uninstall"){LaunchTemporaryUninstaller();return 0;}
                if(args.Length==2&&args[0]=="--remove"){
                    Assert(IsTemporaryUninstaller(Assembly.Location),"無法驗證暫存移除程式");
                    int pid;if(Int32.TryParse(args[1],out pid))try{using(var p=Process.GetProcessById(pid))p.WaitForExit(10000);}catch(ArgumentException){}
                    cleanup=true;return ShowUi(true,false)==DialogResult.OK?0:1;
                }
                bool update=args.Length==1&&args[0]=="--update";
                if(args.Length!=0&&!update)throw new InvalidOperationException("不支援的安裝參數");
                return ShowUi(false,update)==DialogResult.OK?0:1;
            }catch(Exception ex){
                if(args.Length!=1||args[0]!="--self-test")MessageBox.Show(ex.Message,Product,MessageBoxButtons.OK,MessageBoxIcon.Error);
                return 2;
            }finally{if(cleanup)CleanupSelf();}
        }
    }
}
