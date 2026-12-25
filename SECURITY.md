# Reporting security issues

Use [private vulnerability reporting](https://github.com/srktnc/canto-canvas/security/advisories/new) for sensitive reports. Include the affected revision, platform and observed impact. Do not post secrets or private project files in a public issue.

Canto tools are designed for trusted local projects. The stylesheet file loader resolves imports and fonts, the compiler can read included templates, and development commands build and run Rust code. Review an unfamiliar checkout before running it. The in-memory UI parser does not initiate network requests or load local assets automatically.
