# ADR 0001: Windows Virtualization Backend

Status: Proposed

## Context

Rux needs an independent Windows virtualization backend. WSL and Docker runtimes
cannot be execution backends.

## Decision

Use Windows Hypervisor Platform (WHP) for the first implementation, isolated behind
a Rust platform trait. HCS is retained as an alternative only if WHP cannot provide
the required lifecycle or guest communication capabilities.

## Consequences

- Initial development requires the Windows Hypervisor Platform and firmware
  virtualization support.
- Virtualization unit tests use mock implementations.
- Real VM tests require a self-hosted Windows virtualization runner.
- WSL2 remains only a benchmark baseline.

