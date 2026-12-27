# OxenDock Integration Contract

Rux is independent of OxenDock. OxenDock consumes the versioned public API and
must not inspect Rux internals or invoke WSL.

## API version

The initial contract is API `1.0`.

## Required operations

- Detect installation and runtime health.
- List distributions.
- Install, start, stop, restart, and remove distributions.
- Execute guest commands.
- Open an interactive shell.
- Read guest resource and filesystem metadata.
- Read runtime and guest logs.
- Inspect networking.
- Detect Docker installation and daemon status.
- Obtain Docker endpoint information only through a controlled mechanism.

## Docker boundary

Docker is not a Rux dependency. A guest with no Docker installation must report
`NotInstalled`; Rux must never synthesize Docker success or endpoints.
