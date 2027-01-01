<#
.SYNOPSIS
  Produce a privacy-minimized source archive for an Archipelago release candidate.
.DESCRIPTION
  Strict allowlist; never includes local config, .build, target, private media or
  personal avatar/link files. This command does not create/push a git repository.
#>
[CmdletBinding()]
param([string]$Output='')
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if(!$Output){
 $cargo=Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
 if($cargo -notmatch '(?m)^version\s*=\s*"(?<v>\d+\.\d+\.\d+)"'){throw 'Cannot determine version'}
 $Output=Join-Path $root ('.build\release\'+$Matches.v+'\Archipelago-source.zip')
}
$target=[IO.Path]::GetFullPath($Output)
if(Test-Path -LiteralPath $target){throw "Source archive already exists; choose a fresh Output"}
$names=@('Cargo.toml','Cargo.lock','.gitignore','README.md','LICENSE',
 'tools/release-package.ps1','tools/installer.cs','tools/installer.manifest','tools/installer-release.md',
 'tools/sign-update.ps1','tools/benchmark.ps1','tools/desktop-regression.ps1','tools/source-package.ps1',
 'tools/calendar.ps1','tools/towns.cjs','tools/airmap.cjs',
 'docs/PERFORMANCE.md','docs/UPDATES.md','docs/RELEASE-CHECKLIST.md',
 'design/fonts/manrope.ttf','design/fonts/manrope-OFL.txt','design/fonts/notosanstc.ttf','design/fonts/notosanstc-OFL.txt',
 'design/icon-concepts/dao-icon-2.ico','design/icon-concepts/dao-icon-2.png')
$names+=@(Get-ChildItem -LiteralPath (Join-Path $root 'src') -File|Where-Object {$_.Extension -eq '.rs' -or $_.Name -eq 'calendar.csv'}|ForEach-Object {'src/'+$_.Name})
$names=@($names|Sort-Object -Unique)
$paths=@{}
foreach($name in $names){
 $path=Join-Path $root ($name.Replace('/',[IO.Path]::DirectorySeparatorChar))
 $item=Get-Item -LiteralPath $path -ErrorAction Stop
 if($item.PSIsContainer){throw "Not a regular source file: $name"}
 # OneDrive Files On-Demand uses Microsoft CLOUD tags even for ordinary files.
 # Reject symbolic links/junctions and all unknown reparse tags, including parents.
 $node=$item
 while($node -and $node.FullName.StartsWith($root,[StringComparison]::OrdinalIgnoreCase)){
   if($node.Attributes -band [IO.FileAttributes]::ReparsePoint){
     $rawTag=@(& fsutil reparsepoint query $node.FullName 2>$null); $tag=$rawTag|Select-Object -First 1
     if([int]$LASTEXITCODE -ne 0 -or $tag -notmatch '(?i)0x9000[0-9a-f]01a\b'){throw "Unsupported reparse point: $name"}
   }
   if($node.FullName -eq $root){break}
   $parent=Split-Path -Parent $node.FullName;if(!$parent){break};$node=Get-Item -LiteralPath $parent
 }
 $paths[$name]=$item.FullName
}
# Check local-only link and historical shared prototype key without printing them.
$secrets=[Collections.Generic.List[string]]::new()
$privateLink=Join-Path $root 'design\dot-link.txt'
if(Test-Path -LiteralPath $privateLink){$value=[IO.File]::ReadAllText($privateLink).Trim();if($value.Length -gt 20){$secrets.Add($value)}}
$oldAqi=Get-ChildItem -LiteralPath (Join-Path $root '.build') -Directory -Filter 'dot-release-core-*' -ErrorAction SilentlyContinue|Sort-Object LastWriteTime|Select-Object -First 1
if($oldAqi){$f=Join-Path $oldAqi.FullName 'aqi.rs';if(Test-Path -LiteralPath $f){foreach($m in [regex]::Matches([IO.File]::ReadAllText($f),'api_key=([a-zA-Z0-9_-]{12,128})&format=JSON')){$secrets.Add($m.Groups[1].Value)}}}
foreach($name in $names){
 if($name -match '\.(rs|ps1|cjs|cs|md|toml|lock|txt|manifest|csv)$'){
  $s=[IO.File]::ReadAllText($paths[$name])
  foreach($v in $secrets){if($s.Contains($v)){throw "Private local value detected in public source file: $name"}}
 }
}
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force|Out-Null
$zip=[IO.Compression.ZipFile]::Open($target,[IO.Compression.ZipArchiveMode]::Create)
try{foreach($name in $names){[IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$paths[$name],$name,[IO.Compression.CompressionLevel]::Optimal)|Out-Null}}finally{$zip.Dispose()}
$zip=[IO.Compression.ZipFile]::OpenRead($target)
try{
 $actual=@($zip.Entries|ForEach-Object {$_.FullName}|Sort-Object)
 if($actual.Count -ne $names.Count -or (Compare-Object $actual $names)){throw 'Unexpected archive contents'}
 foreach($entry in $zip.Entries){$stream=$entry.Open();try{$got=(Get-FileHash -InputStream $stream -Algorithm SHA256).Hash}finally{$stream.Dispose()};$want=(Get-FileHash -LiteralPath $paths[$entry.FullName] -Algorithm SHA256).Hash;if($want -ne $got){throw "Hash mismatch: $($entry.FullName)"}}
}finally{$zip.Dispose()}
$hash=(Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText(($target+'.sha256'),"$hash  $([IO.Path]::GetFileName($target))`n",[Text.UTF8Encoding]::new($false))
[pscustomobject]@{file=[IO.Path]::GetFileName($target);files=$names.Count;bytes=(Get-Item -LiteralPath $target).Length;sha256=$hash;verified=$true}
