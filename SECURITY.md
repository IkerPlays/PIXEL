# Security

Please report vulnerabilities privately with **Security → Report a vulnerability** on GitHub,
not in a public issue.

- Plugins are WebAssembly modules without imports, with memory and instruction limits.
- Project files are validated: no paths outside the container, size limits, no silent overwrite of newer formats.
- The updater downloads over HTTPS from this repository's releases and verifies SHA-256 against
  `SHA256SUMS`. Packages are not code signed, so this protects against corrupted downloads,
  **not** against a compromised GitHub account. Protect the account with two-factor authentication.
