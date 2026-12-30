# OxenDock ↔ Rux Integration Protocol

Rux (`rux-api`) and OxenDock are **separate, independent Rust projects**.
OxenDock consumes Rux through a versioned integration contract without merging
repositories or introducing WSL as a dependency.

## Contract version

- Crate: `rux-api`
- Current version: `1.0` (`RUX_API_MAJOR = 1`, `RUX_API_MINOR = 0`)
- Compatibility check: `ApiVersion::is_compatible_with(requested)` requires
  matching `major` version and `requested.minor <= current.minor`.

## Discovery & health check

```powershell
rux api info
```

Returns JSON matching `rux_api::IntegrationContract`:

- `api`: `{ "major": 1, "minor": 0 }`
- `health`: `RuntimeHealth` (`status`, `linux_boot_supported: true`,
  `wsl_dependency: false`, `docker_dependency: false`)
- `supported_transports`: `["WindowsNamedPipe", "HcsSerialConsole"]`
- `docker_bridge`: `Option<DockerBridgeEndpoint>` (`null` until a persistent
  authenticated guest Docker bridge is active)

## Security requirements

- **Never** bind an unauthenticated Docker API on `0.0.0.0`.
- Host-to-guest Docker API forwarding must use an authenticated Windows Named
  Pipe (with strict per-user ACLs) or `hvsock` channel, never a world-readable
  TCP listener.
- `DockerBridgeEndpoint.authenticated` records whether the transport enforces
  caller authentication.

## Status

- Versioned `rux-api` contract & compatibility negotiation: **implemented and unit-tested**.
- Live Docker Engine inside Rux guest & authenticated API forwarding to
  OxenDock: **pending** persistent storage + guest networking milestones.
