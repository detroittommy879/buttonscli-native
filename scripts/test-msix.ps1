# Installs the self-signed test package, starts the app from it and checks
# what is different for packaged apps. It trusts the test certificate for the
# whole PC and changes a Windows security setting for buttonscli.exe, so it
# only runs on throwaway CI machines (.github/workflows/msix.yml).
# Windows PowerShell 5.1. Exit code 1 and a FAIL line when a check fails.
param([Parameter(Mandatory)][string]$Package, [Parameter(Mandatory)][string]$Certificate, [string]$OutDir = 'msix-test')
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This script changes PC-wide security settings. It is for CI only.' }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$script:failed = $false
function Check([string]$name, [bool]$ok, [string]$detail = '') {
    if (-not $ok) { $script:failed = $true }
    $line = "$(if ($ok) { 'PASS' } else { 'FAIL' })  $name  $detail"
    Write-Host $line
    Add-Content (Join-Path $OutDir 'results.txt') $line
}
function Note([string]$text) { Write-Host "NOTE  $text"; Add-Content (Join-Path $OutDir 'results.txt') "NOTE  $text" }

Import-Certificate -FilePath $Certificate -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
Add-AppxPackage -Path $Package
$installed = Get-AppxPackage -Name 'ButtonsCLI.Test'
Check 'package installs' ($null -ne $installed) $installed.PackageFullName

$aliases = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps'
$app = Join-Path $aliases 'buttonscli.exe'
Check 'buttonscli alias exists' (Test-Path $app)
$help = (& $app ctl --help 2>&1 | Out-String)
Check 'buttonscli ctl prints help' ($LASTEXITCODE -eq 0 -and $help.Length -gt 100)

# Skip the first-run language dialog on this fresh machine.
$profileDir = Join-Path $env:USERPROFILE '.buttonscli-native\profiles\default'
New-Item -ItemType Directory -Force $profileDir | Out-Null
$settings = '{"schema_version":1,"revision":1,"preferences":{"localization":{"mode":"manual","manual_locale":"en","first_run_language_confirmed":true}}}'
[IO.File]::WriteAllText((Join-Path $profileDir 'native.json'), $settings)

# Runs inside the app's own terminal.
$probe = Join-Path $OutDir 'probe.ps1'
$report = Join-Path $OutDir 'probe.json'
@"
Add-Type -Namespace Probe -Name Native -MemberDefinition '[DllImport("kernel32.dll", CharSet = CharSet.Unicode)] public static extern int GetCurrentPackageFullName(ref int length, System.Text.StringBuilder name);'
`$length = 0
`$identity = [Probe.Native]::GetCurrentPackageFullName([ref]`$length, `$null)
foreach (`$base in `$env:APPDATA, `$env:LOCALAPPDATA) {
    New-Item -ItemType Directory -Force "`$base\buttonscli-msix-probe" | Out-Null
    Set-Content "`$base\buttonscli-msix-probe\file.txt" 'from the shell'
}
New-Item -Force HKCU:\Software\ButtonsCliMsixProbe | Out-Null
@{ has_identity = (`$identity -ne 15700); result = `$identity } | ConvertTo-Json | Set-Content '$report'
"@ | Set-Content $probe

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
function Save-Screen([string]$name) {
    $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = New-Object Drawing.Bitmap $area.Width, $area.Height
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
    $bitmap.Save((Join-Path $OutDir "$name.png"))
    $graphics.Dispose(); $bitmap.Dispose()
}
function Start-App([string]$arguments) {
    Start-Process $app -ArgumentList $arguments
    foreach ($attempt in 1..60) {
        Start-Sleep -Milliseconds 500
        $running = Get-Process buttonscli -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 }
        if ($running) { return $running | Select-Object -First 1 }
    }
}
function Stop-App($process) {
    if ($process -and -not $process.HasExited) {
        [void]$process.CloseMainWindow()
        if (-not $process.WaitForExit(8000)) { $process.Kill(); $process.WaitForExit() }
    }
}

$command = "powershell -NoProfile -ExecutionPolicy Bypass -File $probe"
$process = Start-App "--shell powershell.exe --command 1 `"$command`""
Check 'app opens a window' ($null -ne $process)
if (-not $process) {
    Get-ChildItem (Join-Path $env:USERPROFILE '.buttonscli-native') -Recurse -File -Include '*.log', '*.txt' -ErrorAction SilentlyContinue |
        ForEach-Object { Write-Host "--- $($_.FullName)"; Get-Content $_.FullName -Tail 60 }
    Get-Process buttonscli -ErrorAction SilentlyContinue | Format-List Id, MainWindowHandle, Path, StartTime | Out-Host
    Get-WinEvent -FilterHashtable @{ LogName = 'Application'; StartTime = (Get-Date).AddMinutes(-3) } -ErrorAction SilentlyContinue |
        Where-Object { $_.Message -match 'buttonscli' } | ForEach-Object { Write-Host $_.Message }
}
foreach ($attempt in 1..60) { if (Test-Path $report) { break }; Start-Sleep -Milliseconds 500 }
Start-Sleep -Seconds 1
Save-Screen 'app'
Check 'a shell runs a command inside the packaged app' (Test-Path $report)
if (Test-Path $report) {
    $result = Get-Content -Raw $report | ConvertFrom-Json
    Note "shells have the package's identity: $($result.has_identity) (code $($result.result))"
    # A terminal's shells must write to the real AppData and registry, or
    # npm, pip and friends would install into a private copy.
    foreach ($base in $env:APPDATA, $env:LOCALAPPDATA) {
        Check "shell writes to the real $base" (Test-Path "$base\buttonscli-msix-probe\file.txt")
    }
    Check 'shell writes to the real registry' (Test-Path HKCU:\Software\ButtonsCliMsixProbe)
}
$status = (cmd /c "`"$app`" ctl status 2>&1" | Out-String)
Check 'buttonscli ctl reaches the packaged app' ($LASTEXITCODE -eq 0) $status.Trim()
Check 'settings are in the normal folder' (Test-Path (Join-Path $env:USERPROFILE '.buttonscli-native\logs'))
Stop-App $process

# "Block untrusted fonts" (Exploit protection): the app must not need fonts
# installed in C:\Windows\Fonts.
Set-ProcessMitigation -Name buttonscli.exe -Enable DisableNonSystemFonts
$process = Start-App '--shell powershell.exe'
Check 'app opens with untrusted fonts blocked' ($null -ne $process)
if ($process) {
    # Ask Windows about the running process: 9 is ProcessFontDisablePolicy, bit 0 DisableNonSystemFonts.
    Add-Type -Namespace Probe -Name Mitigation -MemberDefinition '[DllImport("kernel32.dll", SetLastError = true)] public static extern bool GetProcessMitigationPolicy(IntPtr process, int policy, out uint flags, UIntPtr length);'
    $flags = [uint32]0
    $asked = [Probe.Mitigation]::GetProcessMitigationPolicy($process.Handle, 9, [ref]$flags, [UIntPtr]::new(4))
    Check 'the font block is really on for it' ($asked -and ($flags -band 1)) "asked: $asked, flags: $flags"
    Start-Sleep -Seconds 5
    Save-Screen 'untrusted-fonts-blocked'
    Stop-App $process
}

Remove-AppxPackage $installed.PackageFullName
Check 'package uninstalls' ($null -eq (Get-AppxPackage -Name 'ButtonsCLI.Test'))
Check 'settings survive uninstalling' (Test-Path (Join-Path $profileDir 'native.json'))
if ($script:failed) { exit 1 }
