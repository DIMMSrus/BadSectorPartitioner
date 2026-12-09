# Security policy

This tool rewrites partition tables and can write to raw disks. By design, `apply`
requires an explicit `--yes-i-know` flag (or typing «ДА»/«YES» in the GUI) and a backup
checkbox; there is no silent mode and never will be.

## Supported versions

Only the latest release is supported. Disk-handling bugs are fixed forward, not backported.

## Reporting a vulnerability

- Use GitHub's private vulnerability reporting (Security → Report a vulnerability)
  on this repository.
- Do not open public issues for disk-corruption scenarios until a fix is released.
- What counts as a vulnerability: unintended writes outside the selected disk,
  GPT structures written incorrectly against the specification, privilege escalation,
  or vendor-binary substitution (hash pinning bypass in `scripts/fetch_vendor.ps1`).
- What does not: data loss after `apply` on a disk without backup (this is documented
  behaviour), or bad-sector misclassification on dying hardware (hardware is allowed
  to lie; the tool reports what the driver returns).

## Response expectations

Acknowledgement within a few days, fix or a documented mitigation in the next release,
and a CHANGELOG note. No bounties: this is a small MIT project.
