# Rux Performance Validation

No Rux-vs-WSL2 Phase 3 Linux boot benchmark is valid until Rux boots a real guest.

## Required measurements

- Cold boot
- Warm boot
- Shutdown
- Idle host and guest RAM
- Idle CPU
- Filesystem throughput
- Network throughput and latency
- Development build workloads

At least five independent repetitions should be recorded as JSON and Markdown,
including median, minimum, maximum, and standard deviation.
