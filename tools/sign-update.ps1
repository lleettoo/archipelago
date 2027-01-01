#Requires -Version 5.1
[CmdletBinding(DefaultParameterSetName='Release')]
param(
    [Parameter(Mandatory,ParameterSetName='Release')][string]$InstallerPath,
    [Parameter(Mandatory,ParameterSetName='Release')][string]$Version,
    [Parameter(Mandatory,ParameterSetName='Release')][string]$ArtifactUrl,
    [Parameter(Mandatory,ParameterSetName='Release')]
    [Parameter(Mandatory,ParameterSetName='PublicKey')][string]$CertificateThumbprint,
    [Parameter(Mandatory,ParameterSetName='Release')]
    [Parameter(Mandatory,ParameterSetName='PublicKey')][string]$OutputDirectory,
    [Parameter(Mandatory,ParameterSetName='PublicKey')][switch]$ExportPublicKey,
    [Parameter(Mandatory,ParameterSetName='SelfTest')][switch]$SelfTest
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
function Hex([byte[]]$bytes){ [BitConverter]::ToString($bytes).Replace('-','').ToLowerInvariant() }
function PublicBlob([System.Security.Cryptography.RSA]$rsa){
    $p=$rsa.ExportParameters($false)
    if($rsa.KeySize -lt 2048 -or $rsa.KeySize -gt 4096 -or ($rsa.KeySize%8) -ne 0){throw 'Use RSA 2048–4096 bits.'}
    if($p.Exponent.Length -lt 1 -or $p.Exponent.Length -gt 8 -or $p.Modulus.Length -ne ($rsa.KeySize/8)){throw 'Invalid public key dimensions.'}
    $list=New-Object 'System.Collections.Generic.List[byte]'
    foreach($n in @([uint32]0x31415352,[uint32]$rsa.KeySize,[uint32]$p.Exponent.Length,[uint32]$p.Modulus.Length,[uint32]0,[uint32]0)) {
        $list.AddRange([BitConverter]::GetBytes([uint32]$n))
    }
    $list.AddRange([byte[]]$p.Exponent);$list.AddRange([byte[]]$p.Modulus)
    return ,$list.ToArray()
}
function StableVersion([string]$v){
    return $v -cmatch '^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$'
}
function DirectHttpsExe([string]$u){
    if($u.Length -gt 2048 -or $u -cnotmatch '^https://([a-z0-9.-]+)(/[^?#]+)$'){return $false}
    $hostName=$Matches[1];$path=$Matches[2]
    if($hostName.Length -gt 253 -or !$hostName.Contains('.') -or $hostName -cmatch '^[0-9.]+$'){return $false}
    foreach($label in $hostName.Split('.')){
        if($label -cnotmatch '^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$'){return $false}
    }
    foreach($segment in $path.Substring(1).Split('/')){
        if($segment -eq '.' -or $segment -eq '..' -or $segment -cnotmatch '^[A-Za-z0-9._~-]+$'){return $false}
    }
    return $path.EndsWith('.exe',[StringComparison]::Ordinal)
}
function MakePayload([string]$v,[string]$url,[long]$size,[string]$sha){
    if(!(StableVersion $v)){throw 'The stable channel requires x.y.z (not an RC or build suffix).'}
    if(!(DirectHttpsExe $url)){throw 'Artifact URL must be a direct HTTPS .exe URL with no redirect, credentials, query, escapes, or fragment.'}
    if($size -le 0 -or $size -gt 128MB){throw 'Installer must be 1 byte to 128 MiB.'}
    if($sha -cnotmatch '^[a-f0-9]{64}$'){throw 'Invalid SHA-256.'}
    [ordered]@{schema=1;product='Archipelago';channel='stable';arch='x64';version=$v;url=$url;size=$size;sha256=$sha}|ConvertTo-Json -Compress -Depth 3
}
function SignPayload([System.Security.Cryptography.RSA]$rsa,[string]$payload){
    $data=[Text.Encoding]::UTF8.GetBytes($payload)
    $signature=$rsa.SignData($data,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)
    if(!$rsa.VerifyData($data,$signature,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)){throw 'Local signature self-verification failed.'}
    [ordered]@{payload=$payload;signature=(Hex $signature)}|ConvertTo-Json -Compress -Depth 3
}
if($SelfTest){
    $rsa=[Security.Cryptography.RSA]::Create()
    try{
        $rsa.KeySize=2048
        $payload=MakePayload '1.2.3' 'https://release.example.org/Archipelago-Setup-x64.exe' 3 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'
        $wrapped=SignPayload $rsa $payload|ConvertFrom-Json
        $blob=PublicBlob $rsa
        if($wrapped.payload -cne $payload -or [BitConverter]::ToUInt32($blob,0) -ne 0x31415352 -or $blob.Length -ne (24+($rsa.ExportParameters($false)).Exponent.Length+256)){throw 'Fixture public key/payload format failed.'}
        if(DirectHttpsExe 'https://release.example.org/../a.exe'){throw 'URL policy fixture failed.'}
        if(StableVersion '1.02.3'){throw 'Version policy fixture failed.'}
        Write-Output 'Signing self-test PASS (ephemeral fixture, no network, no key persisted).'
    }finally{$rsa.Dispose()}
    return
}
# The signer never creates, exports, or asks for a real private key. Use a previously
# provisioned release-signing certificate whose private RSA key remains in CurrentUser/My.
$thumb=$CertificateThumbprint.Replace(' ','').ToUpperInvariant()
if($thumb -cnotmatch '^[0-9A-F]{40}$'){throw 'Supply the existing certificate SHA-1 thumbprint from CurrentUser/My.'}
$cert=Get-Item -LiteralPath ("Cert:\CurrentUser\My\"+$thumb) -ErrorAction Stop
if($ExportPublicKey){
    $rsa=[Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPublicKey($cert)
    if($null -eq $rsa){throw 'Selected certificate has no RSA public key.'}
    try{
        $hex=Hex (PublicBlob $rsa)
        $out=[IO.Path]::GetFullPath($OutputDirectory)
        if(!(Test-Path -LiteralPath $out)){New-Item -ItemType Directory -Path $out|Out-Null}
        if(!(Test-Path -LiteralPath $out -PathType Container)){throw 'Output directory is not a directory.'}
        $keyPath=Join-Path $out 'publisher-public.hex'
        if(Test-Path -LiteralPath $keyPath){throw 'Refusing to overwrite an existing public key.'}
        [IO.File]::WriteAllText($keyPath,$hex,[Text.UTF8Encoding]::new($false))
        Write-Output $keyPath
    }finally{$rsa.Dispose()}
    return
}
if(!$cert.HasPrivateKey){throw 'Selected certificate has no private key.'}
if($cert.NotBefore -gt (Get-Date) -or $cert.NotAfter -lt (Get-Date)){throw 'Selected certificate is not currently valid.'}
$rsa=[Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($cert)
if($null -eq $rsa){throw 'The selected certificate does not provide an RSA signing key.'}
try{
    $installer=Get-Item -LiteralPath $InstallerPath
    if($installer.PSIsContainer -or $installer.Extension -cne '.exe'){throw 'Installer must be an existing .exe file.'}
    $sha=(Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $payload=MakePayload $Version $ArtifactUrl $installer.Length $sha
    $manifest=SignPayload $rsa $payload
    $hex=Hex (PublicBlob $rsa)
    $out=[IO.Path]::GetFullPath($OutputDirectory)
    if(!(Test-Path -LiteralPath $out)){New-Item -ItemType Directory -Path $out|Out-Null}
    if(!(Test-Path -LiteralPath $out -PathType Container)){throw 'Output directory is not a directory.'}
    $manifestPath=Join-Path $out 'manifest.json'
    $keyPath=Join-Path $out 'publisher-public.hex'
    if((Test-Path -LiteralPath $manifestPath) -or (Test-Path -LiteralPath $keyPath)){throw 'Refusing to overwrite an existing manifest or public key.'}
    [IO.File]::WriteAllText($manifestPath,$manifest,[Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText($keyPath,$hex,[Text.UTF8Encoding]::new($false))
    [PSCustomObject]@{Version=$Version;Size=$installer.Length;SHA256=$sha;Manifest=$manifestPath;PublicKey=$keyPath}
}finally{$rsa.Dispose()}
