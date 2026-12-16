---
name: cloudflare-static-audit
description: Run local repository checks derived from Cloudflare's supply-chain audit guidance. Use when asked to directly check committed npm dependency sources, integrity metadata, or Git revision pinning with CTOLoopRust.
---

# Cloudflare static audit

Select the configured repository, Git ref, and any requested repository-relative scope. Use `HEAD` when the user has not selected a ref. The CTOLoop config and checkout must already exist.

```sh
ctoloop security-audit --repository org/repo --revision HEAD --profile quick --cloudflare-supply-chain --json
```

Omit `--repository` when the config has a single repository. Use `--scope PATH` for each requested path. In the CTOLoopRust checkout, use `target/release/ctoloop` after building the trusted project when the CLI is unavailable on PATH.

Read the JSON even when the command exits with findings. Use the coverage row to tell whether any npm lockfiles were checked. Report the scanned commit, affected lockfile and dependency, and the smallest remediation. Treat missing integrity, plaintext sources and unpinned Git refs as static configuration evidence. Keep hosted registry or CI assumptions explicit and avoid exposing credentials or full dependency URLs.

For a PR, use its number to check newly introduced findings in changed npm lockfiles.

```sh
ctoloop review-pr --repository org/repo --pr 8 --cloudflare-supply-chain --json
```

Read `cloudflare_supply_chain` for the compared commits, number of lockfiles checked and new findings. Keep PR results local unless the operator requests publication.

This skill reads committed metadata using fixed rules. The repository audit writes its report to the configured local audit directory. Keep the target checkout read-only. Use repository evidence and synthetic fixtures to check results. Avoid executing dependency or target code and live validation.

The npm checks implement selected dependency identity and integrity controls from the original guidance. [Cloudflare supply-chain guidance](https://github.com/cloudflare/security-audit-skill/blob/main/skills/security-audit/SUPPLY-CHAIN-AND-RELEASE.md) · [npm lockfile format](https://docs.npmjs.com/cli/v11/configuring-npm/package-lock-json#file-format)
