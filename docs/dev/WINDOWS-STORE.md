# Microsoft Store package (MSIX)

`packaging/msix/AppxManifest.xml` is the template, `packaging/msix/Assets/` the
icons and `scripts/build-msix.ps1` the builder. It needs the Windows SDK.

```powershell
cargo build --release --locked --bin buttonscli
./scripts/build-msix.ps1 -SelfSign   # for testing on your own PC
./scripts/build-msix.ps1 -IdentityName ... -Publisher ... -PublisherDisplayName ...   # for the Store
```

- **For the Store: unsigned.** Microsoft signs MSIX packages after
  certification. The three identity values come from Partner Center → Product
  identity and must match exactly. Save them as the repository variables
  `MSIX_IDENTITY_NAME`, `MSIX_PUBLISHER` and `MSIX_PUBLISHER_DISPLAY_NAME`;
  *Release builds* then also makes a `microsoft-store` artifact to upload.
- **For testing: self-signed.** Each build makes a new certificate and deletes
  its key afterwards. Never put this package on the website or a GitHub
  release: people would have to trust a certificate for their whole PC.

## Trying the test package

Download the `msix-test` artifact of the *MSIX package* workflow. In an
administrator PowerShell:

```powershell
Import-Certificate -FilePath .\ButtonsCLI-test.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople
Add-AppxPackage .\ButtonsCLI-1.0.0-x64-test.msix   # use the real file name
```

It installs next to a normal copy, but both use the same settings in
`%USERPROFILE%\.buttonscli-native`. To clean up, uninstall it from the Start menu
and remove the certificate:

```powershell
Get-ChildItem Cert:\LocalMachine\TrustedPeople | Where-Object Subject -eq 'CN=ButtonsCLI Test' | Remove-Item
```

## What differs in a packaged copy

- `src/msix.rs::is_packaged()` is the one check. The GitHub release check and
  its setting are off there, because the Store updates the app.
- Cool Stuff (scripts that install other tools, one as administrator) is hidden:
  the Store does not accept parts that need elevation.
- The program folder is read-only and its path changes with every version.
  Hand out `msix::alias()`, never `current_exe()`.
- `buttonscli.exe` is an app execution alias, so it works from any terminal.
- There is no `buttonsclictl.exe`: the Store takes one application per package
  and Windows one alias per application. `buttonscli ctl` and `buttonscli mcp`
  do the same for scripts and agents. The copied setup text uses them.

## Fonts

Bundled fonts are compiled into the exe, and egui draws them itself. Windows
never loads them, so they need no installing, and "Block untrusted fonts"
(Exploit protection) does not affect them. Do not add the `SharedFonts`
manifest extension: it installs fonts for every app, and the Store wants
approval for it first.

## Checks

`.github/workflows/msix.yml` builds the test package and runs
`scripts/test-msix.ps1` on a clean Windows runner: install, start, a command in
a real shell, real AppData and registry, `buttonscli ctl`, untrusted fonts
blocked, uninstall. Then it runs the Windows App Certification Kit for
information. Screenshots and reports are in the `msix-test` artifact.
