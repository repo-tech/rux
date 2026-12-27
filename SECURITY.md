# Security

Rux is not yet a VM runtime. Until a real isolation backend exists, no guest
execution or network isolation is claimed.

## Current threat model

- Malicious configuration: reject unknown paths and invalid resource limits.
- Malicious distribution archives: no extraction until secure extraction is implemented.
- Host/guest compromise: guest communication must be deny-by-default and authenticated.
- Supply-chain risk: dependency auditing and reproducible builds are required.
- Privilege escalation: no elevated host operation is intended from guest code.

## Reporting

Do not publish credentials or private keys in issues or commits. Security issues
should be reported through a privately maintained security channel once public
release infrastructure exists.

