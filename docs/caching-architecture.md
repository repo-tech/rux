# Boot Artifact Caching Architecture

Rux includes a content-addressed **boot artifact cache** (`rux-kernel::cache`)
for generated initramfs images.

## Design principles

- **Correctness first**: every cache lookup verifies the on-disk SHA-256
  checksum before returning a hit.
- **Invalidation by construction**: the cache key hashes
  `<rootfs_sha256>:<INITRAMFS_BUILDER_VERSION>`. Changing the rootfs archive or
  bumping `INITRAMFS_BUILDER_VERSION` guarantees a miss.
- **Corruption recovery**: if a cached file is missing or fails checksum
  verification, Rux deletes the corrupted file, removes the manifest entry,
  increments `invalidations` and `errors`, and falls back to a clean rebuild.
- **No arbitrary command caching**: shell command outputs are never cached.
- **Configurable location & budget**: defaults to `%LOCALAPPDATA%\Rux\cache`
  (overridable via `RUX_CACHE_DIR`), with `runtime.cache_max_mb` (default
  `1024` MiB, range `64..=16384`) in `rux.toml`.

## CLI observability

```powershell
rux cache status   # Directory, entry count, total bytes, and stats JSON
rux cache stats    # hits, misses, invalidations, errors, total_ms_saved
rux cache clear    # Deletes cached artifacts and resets counters
```

`rux kernel build-ubuntu-initrd` automatically checks the cache before
rebuilding and stores newly built initramfs images on a miss.
