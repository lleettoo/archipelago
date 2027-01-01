[CmdletBinding()]
param(
    [string]$Version,
    [string]$Executable = '',
    [switch]$SkipSelfTest
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if (!$Version) {
    $cargo = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
    if ($cargo -notmatch '(?m)^version\s*=\s*"(?<v>\d+\.\d+\.\d+)"') { throw 'Cannot find package version in Cargo.toml' }
    $Version = $Matches.v
}
if ($Version -notmatch '^\d+\.\d+\.\d+$' -or ($Version.Split('.') | Where-Object { [int]$_ -gt 65534 })) { throw 'Release version must be numeric major.minor.patch, each component <= 65534' }
if (!$Executable) { $Executable = Join-Path $root 'target\release\dao.exe' }
$exe = (Resolve-Path -LiteralPath $Executable).Path
if ((Get-Item -LiteralPath $exe).Length -lt 4096) { throw 'Expected built release executable' }
$pe = [IO.BinaryReader]::new([IO.File]::OpenRead($exe))
try {
    if ($pe.ReadUInt16() -ne 0x5A4D) {throw 'Expected MZ executable'}
    $pe.BaseStream.Position=0x3C
    $offset=$pe.ReadInt32()
    if($offset -lt 64 -or $offset -gt ($pe.BaseStream.Length - 26)){throw 'Invalid PE offset'}
    $pe.BaseStream.Position=$offset
    if($pe.ReadUInt32() -ne 0x00004550 -or $pe.ReadUInt16() -ne 0x8664){throw 'Expected Windows x64 PE executable'}
    $pe.BaseStream.Position=$offset+24
    if($pe.ReadUInt16() -ne 0x20B){throw 'Expected PE32+ executable'}
} finally {$pe.Dispose()}
$framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$csc = Join-Path $framework 'csc.exe'
if (!(Test-Path -LiteralPath $csc -PathType Leaf)) { throw 'The Windows .NET Framework 4.x x64 C# compiler is required for packaging' }
$releaseRoot = Join-Path $root '.build\release'
$destination = Join-Path $releaseRoot $Version
$stage = Join-Path $releaseRoot ('.stage-' + [guid]::NewGuid().ToString('N'))
$payload = Join-Path $stage 'payload'
New-Item -ItemType Directory -Path $payload -Force | Out-Null
$utf8 = [Text.UTF8Encoding]::new($false)
try {
    # Never recurse through the project's design/ or personal avatar directories.
    # This is the complete, public-distribution allowlist.
    $allow = [ordered]@{
        'Dao.exe' = $exe
        'LICENSE' = Join-Path $root 'LICENSE'
        'design/fonts/manrope.ttf' = Join-Path $root 'design\fonts\manrope.ttf'
        'design/fonts/manrope-OFL.txt' = Join-Path $root 'design\fonts\manrope-OFL.txt'
        'design/fonts/notosanstc.ttf' = Join-Path $root 'design\fonts\notosanstc.ttf'
        'design/fonts/notosanstc-OFL.txt' = Join-Path $root 'design\fonts\notosanstc-OFL.txt'
        'design/icon-concepts/dao-icon-2.ico' = Join-Path $root 'design\icon-concepts\dao-icon-2.ico'
    }
    foreach ($pair in $allow.GetEnumerator()) {
        $target = Join-Path $payload ($pair.Key.Replace('/',[IO.Path]::DirectorySeparatorChar))
        New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
        Copy-Item -LiteralPath $pair.Value -Destination $target
    }
    $noticePath = Join-Path $payload 'NOTICE.txt'
    [IO.File]::WriteAllText($noticePath,@"
群島 Archipelago $Version · Windows x64
公用發行包（不含私人素材）
Archipelago source license: MIT (see LICENSE).
Fonts: Manrope and Noto Sans TC. The SIL Open Font License texts are included beside each font.
Other dependency license texts are collected from the exact locally cached Cargo.lock versions in THIRD-PARTY-NOTICES.txt.
Data attribution:
- Weather: Open-Meteo (https://open-meteo.com/), weather data under CC BY 4.0, https://creativecommons.org/licenses/by/4.0/ ; units/labels and display are transformed. The Free API is for non-commercial use only, https://open-meteo.com/en/terms .
- AQI: Taiwan Ministry of Environment, https://data.gov.tw/dataset/40448
- Maps: Taiwan NLSC 2025 township boundaries (1140318), https://data.gov.tw/dataset/7441, modified/simplified for display; Taiwan Government Open Data License 1.0, https://data.gov.tw/license
- Office calendar: Taiwan government administrative calendar, https://data.gov.tw/dataset/123662, same Taiwan Government Open Data License 1.0
- Lunar calendar: independently generated using System.Globalization.TaiwanLunisolarCalendar, https://learn.microsoft.com/dotnet/api/system.globalization.taiwanlunisolarcalendar ; no HKO source table is distributed.
Muse and Dot use generic fallback visuals unless the user supplies a local image.
This package contains no personal avatar assets, personal conversation links, settings, cache,
Muse character animation packs, or development tools.
Code-signing is performed separately before public distribution.
"@,$utf8)
    $allow['NOTICE.txt'] = $noticePath
    # Compile a license notice from fixed Cargo.lock names and exact local versions only.
    # No package source, cache data or personal paths enter the artifact.
    $thirdParty = Join-Path $payload 'THIRD-PARTY-NOTICES.txt'
    $lockedText = Get-Content -LiteralPath (Join-Path $root 'Cargo.lock') -Raw
    $cargoRoots = @((Join-Path $root '.build\cargo'))
    if ($env:CARGO_HOME) { $cargoRoots += $env:CARGO_HOME }
    $cargoRoots += Join-Path ([Environment]::GetFolderPath('UserProfile')) '.cargo'
    $registryRoots = @($cargoRoots | Select-Object -Unique | ForEach-Object {
        $r = Join-Path $_ 'registry\src'
        if (Test-Path -LiteralPath $r -PathType Container) { Get-ChildItem -LiteralPath $r -Directory | ForEach-Object FullName }
    })
    $noticeBuilder = [Text.StringBuilder]::new()
    [void]$noticeBuilder.AppendLine('Archipelago · third-party notices')
    [void]$noticeBuilder.AppendLine('Exact locally available locked Rust crate versions; includes build-time dependencies for reference.')
    foreach ($block in [regex]::Split($lockedText,'(?m)^\[\[package\]\]\s*$') | Select-Object -Skip 1) {
        if ($block -notmatch '(?m)^name = "(?<name>[A-Za-z0-9_-]+)"') { continue }
        $crateName = $Matches.name
        if ($crateName -eq 'dao') { continue }
        if ($block -notmatch '(?m)^version = "(?<ver>[0-9A-Za-z.+-]+)"') { continue }
        $crateVersion = $Matches.ver
        $candidate = @($registryRoots | ForEach-Object {Join-Path $_ ($crateName+'-'+$crateVersion)} | Where-Object {Test-Path -LiteralPath $_ -PathType Container} | Select-Object -First 1)
        if (!$candidate.Count) { continue } # non-selected architectures/optional crates absent from local compilation cache
        [void]$noticeBuilder.AppendLine("====== $crateName $crateVersion ======")
        $licenses = @(Get-ChildItem -LiteralPath $candidate[0] -File | Where-Object {$_.Name -match '^(LICENSE|LICENCE|COPYING|UNLICENSE|NOTICE)([-._].*)?$'} | Sort-Object Name)
        if (!$licenses.Count) { throw "No license text located for cached locked dependency $crateName $crateVersion" }
        foreach($license in $licenses) {
            [void]$noticeBuilder.AppendLine($license.Name)
            [void]$noticeBuilder.AppendLine((Get-Content -LiteralPath $license.FullName -Raw))
        }
    }
    [IO.File]::WriteAllText($thirdParty,$noticeBuilder.ToString(),$utf8)
    $allow['THIRD-PARTY-NOTICES.txt'] = $thirdParty
    $manifestPath = Join-Path $stage 'payload.sha256'
    $lines = foreach ($key in $allow.Keys) {
        $target = Join-Path $payload ($key.Replace('/',[IO.Path]::DirectorySeparatorChar))
        (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + $key
    }
    [IO.File]::WriteAllLines($manifestPath,[string[]]$lines,$utf8)
    $zip = Join-Path $stage "Archipelago-portable-x64.zip"
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $stream = [IO.File]::Open($zip,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write)
    try {
        $archive = [IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Create,$true)
        try {
            foreach ($key in $allow.Keys) {
                $target = Join-Path $payload ($key.Replace('/',[IO.Path]::DirectorySeparatorChar))
                $entry = $archive.CreateEntry($key,[IO.Compression.CompressionLevel]::Optimal)
                # Reproducible archive ordering/timestamps regardless of local creation time.
                $entry.LastWriteTime = [DateTimeOffset]::new(2020,1,1,0,0,0,[TimeSpan]::Zero)
                $inputStream = [IO.File]::OpenRead($target)
                try { $entryStream = $entry.Open(); try { $inputStream.CopyTo($entryStream) } finally { $entryStream.Dispose() } }
                finally { $inputStream.Dispose() }
            }
        } finally { $archive.Dispose() }
    } finally { $stream.Dispose() }
    # Re-open ZIP, assert exact path set and validate every archive entry against the staged bytes.
    $verify = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        $actual = @($verify.Entries | ForEach-Object FullName)
        if ($actual.Count -ne $allow.Count -or @(Compare-Object @($allow.Keys) $actual).Count) { throw 'ZIP includes unexpected/missing entries' }
        foreach($entry in $verify.Entries) {
            $s=$entry.Open()
            try { $hash=[Security.Cryptography.SHA256]::Create();try{$actualHash=[BitConverter]::ToString($hash.ComputeHash($s)).Replace('-','').ToLowerInvariant()}finally{$hash.Dispose()} } finally {$s.Dispose()}
            $expected=(Get-FileHash -LiteralPath (Join-Path $payload ($entry.FullName.Replace('/',[IO.Path]::DirectorySeparatorChar))) -Algorithm SHA256).Hash.ToLowerInvariant()
            if($actualHash -ne $expected){throw ('ZIP hash mismatch: '+$entry.FullName)}
        }
    } finally {$verify.Dispose()}
    $asm = Join-Path $stage 'AssemblyInfo.cs'
    [IO.File]::WriteAllText($asm, @"
using System.Reflection;
[assembly: AssemblyTitle("群島 Archipelago Setup")]
[assembly: AssemblyProduct("Archipelago")]
[assembly: AssemblyDescription("Per-user Windows x64 installer")]
[assembly: AssemblyVersion("$Version.0")]
[assembly: AssemblyFileVersion("$Version.0")]
"@,[Text.UTF8Encoding]::new($true))
    $setup = Join-Path $stage 'Archipelago-Setup-x64.exe'
    $icon = Join-Path $root 'design\icon-concepts\dao-icon-2.ico'
    $src = Join-Path $PSScriptRoot 'installer.cs'
    $manifest = Join-Path $PSScriptRoot 'installer.manifest'
    # Native Windows .NET Framework csc. The embedded ZIP makes setup self-contained.
    & $csc /nologo /target:winexe /platform:x64 /optimize+ /utf8output /reference:System.dll /reference:System.Core.dll /reference:System.Windows.Forms.dll /reference:System.Drawing.dll "/reference:$framework\System.IO.Compression.dll" "/reference:$framework\System.IO.Compression.FileSystem.dll" "/win32manifest:$manifest" "/win32icon:$icon" "/resource:$zip,PayloadZip" "/resource:$manifestPath,PayloadManifest" "/out:$setup" $src $asm
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $setup -PathType Leaf)) { throw "Installer compilation failed: $LASTEXITCODE" }
    if (!$SkipSelfTest) {
        $p = Start-Process -FilePath $setup -ArgumentList '--self-test' -Wait -PassThru -WindowStyle Hidden
        if ($p.ExitCode -ne 0) { throw "Installer isolated extraction/rollback self-test failed: $($p.ExitCode)" }
    }
    $zipHash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    $setupHash = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
    $hashes = Join-Path $stage 'SHA256SUMS.txt'
    [IO.File]::WriteAllLines($hashes,[string[]]@("$setupHash  Archipelago-Setup-x64.exe","$zipHash  Archipelago-portable-x64.zip"),$utf8)
    $metadata=Join-Path $stage 'release-artifacts.json'
    $obj=[ordered]@{
        version=$Version;architecture='x64';selfTest=(!$SkipSelfTest)
        setup=[ordered]@{name='Archipelago-Setup-x64.exe';size=(Get-Item -LiteralPath $setup).Length;sha256=$setupHash;authenticode=(Get-AuthenticodeSignature -LiteralPath $setup).Status.ToString()}
        portable=[ordered]@{name='Archipelago-portable-x64.zip';size=(Get-Item -LiteralPath $zip).Length;sha256=$zipHash}
        payloadAuthentiCode=(Get-AuthenticodeSignature -LiteralPath $exe).Status.ToString()
        files=@($allow.Keys)
    }
    [IO.File]::WriteAllText($metadata,($obj|ConvertTo-Json -Depth 6),$utf8)
    New-Item -ItemType Directory -Path $destination -Force | Out-Null
    foreach($artifact in @($setup,$zip,$hashes,$metadata,$manifestPath)){
        Copy-Item -LiteralPath $artifact -Destination (Join-Path $destination ([IO.Path]::GetFileName($artifact))) -Force
    }
    Get-Content -LiteralPath (Join-Path $destination 'release-artifacts.json') -Raw
    Write-Output "Release output: $destination"
}
finally {
    # This uniquely named temporary build directory is the only recursive removal.
    $resolved = (Resolve-Path -LiteralPath $stage -ErrorAction SilentlyContinue).Path
    $allowed = [IO.Path]::GetFullPath($releaseRoot).TrimEnd('\') + '\'
    if ($resolved -and $resolved.StartsWith($allowed,[StringComparison]::OrdinalIgnoreCase) -and ([IO.Path]::GetFileName($resolved) -match '^\.stage-[0-9a-f]{32}$')) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
