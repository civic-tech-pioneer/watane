# S220: shell sandbox boundary needs a decision

The branch contains a partial host implementation and fake-Claude checks. It does not complete S220 and must not merge.

Claude Code's current sandbox can express a read allowlist for Bash: `permissions.blockReadsOutsideWorkingDirectories` and `sandbox.filesystem.denyRead` with narrower `allowRead`. The host branch writes both. The real binary still needs the Linux and macOS CI probe before that claim can be accepted. No cloud run here called a real provider.

The separate network promise is blocked. Claude Code documents that `sandbox.network.allowedDomains` and `strictAllowlist` restrict sandboxed shell commands, while `WebFetch` and `WebSearch` run in Claude's process outside that sandbox. The shell grant currently includes both. A host-owned settings object cannot make those tools obey the sandbox domain list. Source: https://code.claude.com/docs/en/sandboxing#what-runs-outside-the-sandbox and https://code.claude.com/docs/en/sandboxing#hosts-outside-your-allowed-domains.

One product choice is needed:

1. Drop `WebFetch` and `WebSearch` from the shell grant until a separate confinement exists. Recommended: preserves the domain promise for program network access, but removes the two web tools. Undo is a grant-table and tool-list change.
2. Keep the web tools and explicitly scope the domain promise to Bash. This changes the story and consent words; undo requires tightening existing profiles and grants.
3. Add a host egress or per-tool filtering mechanism. This conflicts with the human's V27 instruction against a host egress component and needs a new boundary design.

There is also a test gate: a CI probe with the real `claude` binary, a local scripted API endpoint and no real provider calls must prove the read block on Linux and macOS. If its actual sandbox cannot enforce the read allowlist, S220 stays blocked under the user's explicit condition.
