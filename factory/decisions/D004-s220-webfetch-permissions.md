# S220: deputy ruling after PR #256's BLOCKED commit

Keep `WebFetch` and `WebSearch` in the shell grant and keep the domain promise.
The host writes `WebFetch(domain:<d>)` permission allows, one for each
allowlisted domain, and no bare `WebFetch` allow. The non-interactive shell run
uses `--permission-prompts=none`, so an unlisted fetch cannot be approved by a
prompt. A redirect to a different host returns its new URL and needs a new
matching rule. `WebSearch` uses Anthropic's server-side search backend; it
reaches no host from the participant's machine. The sandbox's domain list and
strict mode continue to govern sandboxed commands. No host egress component
is added (V27).

The host test compares the complete set of WebFetch rules. The CI probe uses
the real Claude binary with a loopback scripted Messages API on Linux and
macOS to check a workspace read, an outside read and an out-of-list WebFetch.
It makes no real provider call.
