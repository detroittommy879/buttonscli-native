# Builds the Windows MSIX package from already built release binaries:
#
#   cargo build --release --locked --bin buttonscli
#   ./scripts/build-msix.ps1 -SelfSign   # to test on your own PC
#   ./scripts/build-msix.ps1 -Store      # to upload to Partner Center
#
# -Store uses the identity reserved in Partner Center and leaves the package
# unsigned, because Microsoft signs Store packages itself. -SelfSign makes a throwaway certificate for testing on your own PC and writes
# ButtonsCLI-test.cer beside the package. Details: docs/dev/WINDOWS-STORE.md.
[CmdletBinding()]
param(
    # X.Y.Z; the package gets X.Y.Z.0 (the Store wants the last part to be 0).
    [string]$Version,
    [string]$DisplayName = 'ButtonsCLI',
    [string]$IdentityName = 'ButtonsCLI.Test',
    [string]$Publisher = 'CN=ButtonsCLI Test',
    [string]$PublisherDisplayName = 'ButtonsCLI Test',
    [string]$BinaryDir,
    [string]$OutDir,
    [switch]$SelfSign,
    [switch]$Store
)
$ErrorActionPreference = 'Stop'
if ($Store) {
    if ($SelfSign) { throw 'Use -Store or -SelfSign, not both: a test certificate must not carry the Store identity.' }
    # From Partner Center > Product identity. Not secret: every installed copy
    # shows them. They must match exactly, and the display name must be one
    # reserved there (Manage app names), including the space.
    $DisplayName = 'Buttons CLI'
    $IdentityName = 'detroittommy879.ButtonsCLI'
    $Publisher = 'CN=EBF1BBC2-E22D-485F-BE0D-2EB5F17C4EC0'
    $PublisherDisplayName = 'detroittommy879'
}
$root = Split-Path -Parent $PSScriptRoot
if (-not $BinaryDir) { $BinaryDir = Join-Path $root 'target\release' }
if (-not $OutDir) { $OutDir = Join-Path $root 'target\msix' }
if (-not $Version) {
    $Version = (cargo metadata --no-deps --format-version 1 --manifest-path (Join-Path $root 'Cargo.toml') |
        ConvertFrom-Json).packages.Where({ $_.name -eq 'buttonscli' }).version
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Version must be X.Y.Z, got '$Version'." }

function Find-SdkTool([string]$name) {
    $found = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\$name" -ErrorAction SilentlyContinue |
        Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
    if (-not $found) { throw "$name not found. Install the Windows SDK (winget install Microsoft.WindowsSDK.10.0.26100)." }
    $found.FullName
}
function Invoke-Tool([string]$tool, [string[]]$arguments) {
    & $tool @arguments | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path -Leaf $tool) failed with exit code $LASTEXITCODE." }
}

New-Item -ItemType Directory -Force $OutDir | Out-Null
$stage = Join-Path $OutDir 'layout'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory $stage | Out-Null
Copy-Item (Join-Path $BinaryDir 'buttonscli.exe') $stage
foreach ($name in 'LICENSE-MIT', 'LICENSE-APACHE', 'THIRD_PARTY.md') { Copy-Item (Join-Path $root $name) $stage }
Copy-Item -Recurse (Join-Path $root 'assets\fonts') (Join-Path $stage 'licenses')
Remove-Item (Join-Path $stage 'licenses\*') -Include '*.ttf', '*.otf'
Copy-Item -Recurse (Join-Path $root 'packaging\msix\Assets') $stage

$escape = { param($text) [Security.SecurityElement]::Escape($text) }
$manifest = [IO.File]::ReadAllText((Join-Path $root 'packaging\msix\AppxManifest.xml'))
$manifest = $manifest.Replace('@IDENTITY_NAME@', (& $escape $IdentityName)).
    Replace('@PUBLISHER@', (& $escape $Publisher)).
    Replace('@PUBLISHER_DISPLAY_NAME@', (& $escape $PublisherDisplayName)).
    Replace('@DISPLAY_NAME@', (& $escape $DisplayName)).
    Replace('@VERSION@', "$Version.0").Replace('@ARCH@', 'x64')
[IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $manifest)

# resources.pri tells Windows which icon size to use.
$makepri = Find-SdkTool 'makepri.exe'
$config = Join-Path $OutDir 'priconfig.xml'
Invoke-Tool $makepri @('createconfig', '/cf', $config, '/dq', 'en-US', '/o')
# One pri file: without this, scales go to files meant for resource packages.
$xml = [xml](Get-Content -Raw $config)
$packaging = $xml.SelectSingleNode('//packaging')
if ($packaging) { [void]$packaging.ParentNode.RemoveChild($packaging) }
$xml.Save($config)
Invoke-Tool $makepri @('new', '/pr', $stage, '/cf', $config, '/mn', (Join-Path $stage 'AppxManifest.xml'),
    '/of', (Join-Path $stage 'resources.pri'), '/o')

$package = Join-Path $OutDir "ButtonsCLI-$Version-x64$(if ($SelfSign) { '-test' } elseif ($Store) { '-store' }).msix"
Invoke-Tool (Find-SdkTool 'makeappx.exe') @('pack', '/d', $stage, '/p', $package, '/o')

if ($SelfSign) {
    $certificate = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature `
        -FriendlyName 'ButtonsCLI MSIX test' -CertStoreLocation 'Cert:\CurrentUser\My' -NotAfter (Get-Date).AddMonths(6) `
        -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    try {
        Invoke-Tool (Find-SdkTool 'signtool.exe') @('sign', '/fd', 'SHA256', '/sha1', $certificate.Thumbprint, $package)
        Export-Certificate -Cert $certificate -FilePath (Join-Path $OutDir 'ButtonsCLI-test.cer') | Out-Null
    } finally {
        # The key signs this one package and is then gone, so nobody can sign
        # anything else that a PC trusting this certificate would accept.
        Remove-Item "Cert:\CurrentUser\My\$($certificate.Thumbprint)" -DeleteKey
    }
}
Write-Output $package
