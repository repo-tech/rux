# Windows Explorer Integration

Rux provides optional per-user `Open in Rux` context menu registration for
Windows folders using `HKCU\Software\Classes`.

## Why HKCU?

- **No administrator privileges required.**
- **Does not modify system-wide (`HKLM`) or unrelated user registry keys.**
- Works natively on Windows 10 and under **"Show more options"** (classic
  context menu) on Windows 11.

## Commands

```powershell
# Register 'Open in Rux' for folders and folder backgrounds
rux explorer install

# Check registration status
rux explorer status

# Remove only Rux's own registry keys
rux explorer uninstall
```

## Registry keys managed

- `HKCU\Software\Classes\Directory\shell\OpenInRux`
- `HKCU\Software\Classes\Directory\shell\OpenInRux\command`
- `HKCU\Software\Classes\Directory\Background\shell\OpenInRux`
- `HKCU\Software\Classes\Directory\Background\shell\OpenInRux\command`

## Current status & limitations

- Today, the context menu invokes `rux path "%1"` / `rux path "%V"` because Rux
  does not yet run a persistent guest daemon or Windows Terminal launcher
  profile that mounts host folders into the Linux guest.
- Top-level Windows 11 modern context menu integration requires a signed sparse
  MSIX package with `IExplorerCommand`. That is not yet packaged.
