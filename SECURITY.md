# Security Policy

## Supported Versions

Security fixes are provided for the latest release of **Batinfo**:

| Version | Supported |
| :--- | :--- |
| `1.0.x` | :white_check_mark: Supported |
| `< 1.0.0` | :x: Unsupported |

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, report them privately using GitHub Security Advisories:

- **Private Vulnerability Reporting**: https://github.com/bat1sta4751/Batinfo/security/advisories/new

When submitting a report, please include as much of the following as possible:

- Batinfo version (`Settings → Copy Diagnostics` header or release tag) and installation type (Installer vs. Portable).
- Windows version and architecture.
- A clear description of the issue and step-by-step instructions to reproduce it.
- Impact assessment (e.g., privilege escalation, unsafe HID parsing, installer path traversal, DLL hijacking, settings corruption).

### Response Timeline

- **Acknowledgment**: Within 3–5 business days.
- **Triage & Fix**: Confirmed vulnerabilities will be prioritized and patched in a point release (`1.0.x`).
- **Disclosure**: Coordinated public disclosure once a fixed release is published.

## Security Design & Privacy

Batinfo is designed with a minimal attack surface:

- **No network access or telemetry**: Batinfo makes zero outbound network connections and sends no analytics, crash dumps, or device data anywhere.
- **Zero external crates**: Built in pure Rust with no third-party crate dependencies, calling only built-in Windows system DLLs.
- **No administrator privileges**: Both `Batinfo.exe` and `Batinfo-Setup.exe` run strictly per-user (`%LocalAppData%` and `HKCU`) without requesting UAC elevation or installing kernel drivers.
- **Read-only peripheral monitoring**: Communicates only with battery/status HID, `CfgMgr32`, and `XInput` interfaces; it does not hook or log keyboard input or mouse movement.

## Verifying Releases

Every official release on GitHub includes a `SHA256SUMS.txt` file and is built from source. You can verify a downloaded file in PowerShell before running it:

```powershell
Get-FileHash .\Batinfo-1.0.0-Setup.exe -Algorithm SHA256
```

Compare the output hash against the corresponding entry in `SHA256SUMS.txt` from the [GitHub Releases](https://github.com/bat1sta4751/Batinfo/releases) page.

> **Note on Windows SmartScreen**: Because Batinfo is an open-source, community-maintained project without a paid Authenticode certificate, Windows Defender SmartScreen may display an "Unknown publisher" prompt on new releases. You can inspect the source code, verify checksums against the GitHub Actions release build, or compile locally with `cargo build --release`.

## Out of Scope

- Firmware or hardware vulnerabilities inside third-party wireless peripherals or dongles.
- Windows SmartScreen reputation warnings on unsigned binaries.
- Attacks that require an attacker to already have local code execution under the victim's Windows account.
