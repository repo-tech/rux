# Windows / Linux Filesystem Integration

## Path translation contract

Rux maps Windows drive-letter paths deterministically under `/mnt/<drive>/...`:

| Windows Path | Linux Path |
| --- | --- |
| `C:\Projects\demo` | `/mnt/c/Projects/demo` |
| `D:\My Folder\नमस्ते` | `/mnt/d/My Folder/नमस्ते` |
| `\\?\C:\work\sub\` | `/mnt/c/work/sub` |
| `E:\` | `/mnt/e` |

Inspect any path translation from the CLI:

```powershell
rux path "C:\Projects\demo"
```

UNC paths (`\\server\share`), relative paths, empty strings, and NUL-containing
paths are rejected rather than guessed.

## Shared filesystem status

Host-to-guest directory sharing (Plan9 / virtio-fs / Hyper-V-supported file
sharing inside the Ubuntu guest) is **not yet implemented**. Rux avoids unsafe
file-copy shortcuts and will enable live bidirectional mounts only once a
supported HCS/Hyper-V sharing channel is wired and tested for Unicode,
permissions, spaces, and concurrent Windows/Linux edits.
