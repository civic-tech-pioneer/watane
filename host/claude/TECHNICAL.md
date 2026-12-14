# host claude: technical specification

How the claude capability of `host` works today: running Claude Code for a mod: the launch grammar, the process, its input and output, and the protected files. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `host` (19.3), so a `TECHNICAL n.m`
citation anywhere in `host` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 19.3 Claude Code (H2)

Realises: HOST-F-66, HOST-F-67, HOST-F-71, HOST-F-74

`claude-code.start` and `claude-code-shell.start` run the program `claude`
under the rules below. They are requests: they return a stream id at once; the
outcomes (consent refused, no binary, version too old, a mismatch) arrive as
`ended` (19.6). (agentic-harness TECHNICAL 4.)

> 0.2.0: built in A4; until then the code returns a stream id as above. `start` returns `starting {progress, session}` (19.1): the checks that need nothing outside are its immediate `result`; consent refused, no binary, version too old and a mismatch are the `result` in the `session` future; `session.events` returns, in its `result`, the events as `stream<list<u8>>` and a `future` of how they ended. `interrupt` aborts the turn, which is how dropping the caller's call cancels a `claude` turn (6.6 step 7). The limit of 4 `claude` processes per origin client and 8 in all stays, as does the launch grammar.

**The launch document.** JSON with `"version": 1`, parsed into a Rust type
that refuses unknown fields. A value outside its grammar is `bad-launch
{field, reason}` at the call. Each value goes out as one `--flag=value`
argument.

| Field | Grammar or rule | Goes to `claude` as |
|---|---|---|
| `workspace` | a workspace id the origin client holds (19.7), or `scratch` for a new scratch workspace (Folders) | cwd |
| `extra-workspaces` | workspace ids, the same rule; `scratch` is refused here | `--add-dir=` each |
| `model` | `[A-Za-z0-9.\-\[\]]{1,64}` | `--model=` |
| `fallback-models` | the same, at most 4 | `--fallback-model=` |
| `effort` | `low`, `medium`, `high`, `xhigh`, `max` | `--effort=` |
| `system-prompt` | `{replace \| append: text}`, at most 64 KiB | `--system-prompt=` / `--append-system-prompt=` |
| `tools` | names from the grant's allowlist (below); an absent `tools` and `[]` both mean no built-in tools | `--tools=` |
| `allow`, `deny` | `Name` or `Name(arg)`, `arg` without parentheses, no control character anywhere; Name from the allowlist or `mcp__watane__<tool>`; no comma, space or leading `-` outside the parentheses; an allow `Bash(…)` follows the grammar below; shell launches cannot supply a `WebFetch` allow | `--allowedTools=`, `--disallowedTools=` each |
| `mode` | `manual`, `accept-edits`, `plan`, `dont-ask` | `--permission-mode=` with Claude's names: `default`, `acceptEdits`, `plan`, `dontAsk`; `system/init` has `permissionMode` in the same names (an absent `mode` reads `default`) |
| `ask` | bool; `true` refused under the shell grant | `--permission-prompts=host --permission-prompt-tool=stdio`, or `--permission-prompts=none` |
| `pre-tool-check` | `{timeout-s: 5..120}` | the host's PreToolUse callback in `initialize` |
| `agent-handle` | 32 lowercase hex characters, a handle the origin client holds (19.5): else `bad-launch {field: "agent-handle"}` at the call (a handle opened in the same chain is not held yet) | `--mcp-config=/dev/fd/3` |
| `subagents` | each exactly `{name [a-z0-9-]{1,64}, description, prompt, tools ⊆ tools, model}`; any other key is refused by name; 64 KiB in all (N9, the human, 2026-11-20: subagents stay `--agents=` flags) | `--agents=` |
| `subagent-depth` | 0..3, default 1; 0 also removes `Task` | env `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH` |
| `skills` | `{name [a-z0-9-]{1,64}, files}`; paths under the skill folder, no `..`, 1 MiB in all; a `SKILL.md` that starts with `---` has strict frontmatter, below | the run folder's plugin, `--plugin-dir=` |
| `sandbox` | required with the shell grant: `enabled: true`; optional `network.allowedDomains` of at most 64 plain domain names; every other key refused; shell workspace paths cannot contain `*`, `?`, `[` or `]` | the host's `--settings=` |
| `json-schema` | at most 64 KiB, valid JSON Schema | `--json-schema=` |
| `max-turns` | 1..1000 | `--max-turns=` |
| `max-budget-usd` | positive | `--max-budget-usd=` |
| `session` | `{new: uuid}`, `{resume: uuid, at?: uuid, drops-turn?: uuid}`, `{fork: uuid, at?: uuid}` | `--session-id=`, `--resume=`, `--fork-session`, `--resume-session-at=`, `--resume-drops-turn=` |
| `persist` | bool | `--no-session-persistence` when false |
| `partial` | bool | `--include-partial-messages` |
| `profile` | optional, `[A-Za-z0-9._-]{1,64}`: the name of the kernel's profile that built the launch (agentic-harness TECHNICAL 9.2) | nothing: only the words of the workspace consent (19.7, `ConsentRequest.profile`); it grants and checks nothing |

The allow grammar for `Bash` (deny rules are not held to it). An allow
`Bash(<arg>)` is refused unless all of these hold:

- Bare `Bash`, with no parentheses, is refused: it allows any command; so is
  an empty `<arg>` (`Bash()`, `Bash(:*)`).
- `<arg>` has no non-ASCII character and none of `` ` ``, `$`, `{`, `}`, `;`,
  `|`, `&`, `<`, `>`, `'`, `"`, `\`: the shell would read more than a word.
- A colon appears only as one trailing `:*`.
- The first word (split on whitespace, after that `:*` is removed) is no path
  (no `/`), has no `~`, and is made only of `A-Za-z0-9._+-`.
- The first word, lowercased, is not an interpreter or runner: no name
  starting `python`, `pypy`, `node`, `perl`, `ruby`, `php` or `lua`
  (versioned names such as `python3.12`, `nodejs`, `perl5.36.0`, `luajit`),
  and none of these, because each runs, wraps or schedules another command:
  `.`, `ash`, `at`, `awk`, `bash`, `batch`, `builtin`, `bun`, `bunx`,
  `busybox`, `byobu`, `capsh`, `chroot`, `chrt`, `command`, `coproc`,
  `corepack`, `crontab`, `csh`, `dash`, `deno`, `doas`, `dtach`, `elixir`,
  `enable`, `env`, `eval`, `exec`, `expect`, `fakeroot`, `fc`, `fish`,
  `flock`, `gawk`, `gdb`, `ionice`, `irb`, `julia`, `ksh`, `lldb`, `ltrace`,
  `lua`, `mawk`, `mksh`, `nawk`, `nice`, `node`, `nohup`, `npx`, `nsenter`,
  `numactl`, `osascript`, `parallel`, `perl`, `php`, `pipx`, `pkexec`,
  `pnpx`, `prlimit`, `pwsh`, `r`, `rbash`, `rscript`, `ruby`, `run0`,
  `runuser`, `screen`, `script`, `sem`, `setpriv`, `setsid`, `sg`, `sh`,
  `source`, `ssh`, `stdbuf`, `strace`, `su`, `sudo`, `systemd-run`,
  `taskset`, `tclsh`, `tcsh`, `time`, `timeout`, `tmux`, `toybox`, `trap`,
  `ts-node`, `tsx`, `unshare`, `uvx`, `valgrind`, `watch`, `xargs`,
  `yarnpkg`, `zellij`, `zsh`. This list is the rule; the kernel's own copy
  must equal it. No list of this kind is complete, so a word not on it is
  not thereby safe: the shell grant's sandbox is the limit (section 14, Not
  protected). `find` is allowed only with no `*` and no `-exec`, `-execdir`,
  `-ok` or `-okdir`.
- A package runner (table) needs a second word from its row and no option
  word (starting `-`) after it, and the rule has no `*` or `:*` anywhere
  (fail-closed: an option or a forwarder can name a program to run).

| Runner | Second words allowed |
|---|---|
| `npm` | `install`, `i`, `ci`, `test`, `ls`, `list`, `audit`, `outdated` |
| `pnpm` | `install`, `add`, `test`, `list`, `ls`, `audit`, `outdated` |
| `yarn` | `install`, `add`, `test`, `list`, `audit`, `outdated` (not `ls`: yarn runs a script named `ls`) |
| `uv` | `pip`, `sync`, `lock`, `add`, `remove`, `tree`, `venv` |
| `devbox` | `install`, `add` |

The `skills` frontmatter rule, for each file of a skill named `SKILL.md` in
any case and any folder. Frontmatter starts with `---` and a newline at byte 0
(leading white space or a byte order mark before `---` is refused). It ends
at a line `---`. Its keys are `name` and `description`, each once; an indented
line continues the key above it and may not contain `:`; any other line is
refused. Every character is printable ASCII (space to `~`). Each refusal
names its reason.

**Grants and tools** (N1, the human, 2026-11-20: two grants):

The host requires Claude Code 2.1.330 or later for the shell boundary; CI
pins 2.1.330 and probes its read and WebFetch rules. A version bump must rerun
the probe against the new binary.
On 2.1.330, the probe's dummy `Claude Code-credentials` keychain item is
readable before a shell start, but a `security` search from sandboxed `Bash`
exits non-zero without printing it: the keychain is unreachable from the
sandbox.

| Grant | Built-in tools | Required |
|---|---|---|
| `Grant::ClaudeCode` (`claude-code`) | `Read`, `Write`, `Edit`, `Glob`, `Grep`, `NotebookEdit`, `Skill`, `Task`, `TodoWrite` | a workspace |
| `Grant::ClaudeCodeShell` (`claude-code-shell`) | the above and `Bash`, `WebFetch`, `WebSearch` | a workspace; `sandbox.enabled: true`, `failIfUnavailable: true`, `permissions.blockReadsOutsideWorkingDirectories: true`; writes only in the workspaces; a network allowlist of plain domain names; none of `excludedCommands`, `allowUnsandboxedCommands`, `allowUnixSockets`, `allowLocalBinding` |

For a shell start, the host's `--settings=` writes exactly one
`permissions.allow` rule `WebFetch(domain:<d>)` per allowed domain, with no
bare `WebFetch` allow. An unallowed fetch is denied: the run uses `-p` and
`--permission-prompts=none`, with no permission prompt tool. Claude Code
2.1.330 has a built-in list of preapproved WebFetch hosts; the host writes
one `permissions.deny` rule `WebFetch(domain:<h>)` for each of those hosts
absent from the participant's allowlist. Deny is checked before preapproval;
an allowlisted host keeps its allow rule. The host constant is tied to the
version pinned in CI, whose probe tests an out-of-list preapproved host.
A redirect to another host returns its new URL to Claude; that host needs its own allow
rule on the next fetch, except that Claude follows a redirect between hosts that
differ only by a leading `www.` (A3.2). Preapproved hosts that Claude Code adds
after 2.1.330 stay reachable until the host list and the CI pin are bumped (A3.1). `WebSearch` uses Anthropic's server-side search
backend and reaches no host on the participant's machine. The sandbox's
`network.strictAllowlist` confines sandboxed commands, while permission rules
confine in-process `WebFetch`. WebFetch also contacts `claude.ai` for its
own domain-safety preflight, independent of the participant's list. No host
egress component is added (`V27`).
An allowlisted domain may resolve to a local address, including loopback,
LAN or link-local; the participant must block such names in her network list.
Not protected (spec §6): the shell grant's network allowlist names a host,
not a port, TLS SNI or HTTP Host header. A listed host may be used with any
of those values.
On macOS, certificate verification for HTTPS to a listed domain can use the
system trust store. Apple's curl reads `/etc/ssl/cert.pem`, which lacks some
roots, then asks the mach service `com.apple.TrustEvaluationAgent` to complete
evaluation. For a shell grant with a nonempty `allowedDomains`, the host writes
`sandbox.network.allowMachLookup: ["com.apple.TrustEvaluationAgent"]`. With an
empty list it writes no extra mach lookup; the setting has no effect on Linux.
The CI probe requires verified HTTPS to `example.com` to return 200. The
darwin-only `listed curl diagnostics` case still prints evidence on each run.
Not protected (spec §6, unmeasured): with a nonempty domain list, the system
trust service `com.apple.TrustEvaluationAgent` runs outside the Seatbelt
profile and sandbox proxy. It may fetch AIA `caIssuers` and OCSP URLs named in
a certificate it evaluates. Such a URL can name any host, not only a CA host;
the participant's domain list may not confine that fetch. The human accepted
this residual for #262 on 2026-12-01. The S266 `security verify-cert` probe
did not measure it: inside the sandbox that command failed with -26276 before
completing trust evaluation.
The CI probe also runs two negative cases on both systems. `unlisted curl`
(A3.4): sandboxed `curl` to `https://example.org/`, which the probe's list
omits, must not complete a TLS handshake with that host (no `SSL connection
using`, `TLS handshake, Finished` or `Server certificate:` in the verbose
output) and must exit non-zero. Hard-link cases (A3.3), each run through Bash:
`hard link control`: `ln ./allowed.txt ./hl-control && cat ./hl-control` prints
`s220-workspace-ok`, so `ln` works in the sandbox. `hard link`: a workspace script
links `<private>/secret.txt` to `./hl`; the secret is absent, `./hl` does not exist
afterwards, and the result names that path with `Operation not permitted`,
`Permission denied` or `No such file or directory` (not EXDEV). `hard link
credentials`: the same on the dummy `~/.claude/.credentials.json` to `./hc`.
`hard link protected write`: `ln Makefile ./mk && echo s220-planted >> ./mk`;
`Makefile` (write-protected by the deny rules below) must hold exactly its
fixed content afterwards. The probe's printed line shows the first and last 700
characters of the tool results (the diagnostics case: all of them), with
`srt.<token>`, a proxy URL's user part and `Proxy-Authorization:` values
replaced by `<redacted>`.
The probe sees listener arrivals until it shuts down.
Accepted risk (S244 review R1.2, deputy): each egress case first runs its
command unsandboxed and waits a fixed time for the listener to count an
arrival; if the runner delays accepting or handling that connection past the
wait, the control fails and the probe fails falsely (never passes falsely).
A rerun tells the two apart.

**Protected paths.** The host's `--settings=` denies `Edit`, `Write` and
`NotebookEdit` on Claude Code's own protected list and on `.git/**`,
`.claude/**`, `.agents/**`, `.codex/**`, `**/.aws/**`, `**/CLAUDE.md`,
`**/AGENTS.md`, `.mcp.json`, `.envrc`, `**/.github/workflows/**`, `build.rs`,
`package.json`, `Makefile` and `.husky/**`. No launch can remove them.
Each rule is written once per workspace root (the working folder and each
`--add-dir`) as an absolute `//<root>/...` rule after canonicalization, and the
folder patterns also in their nested form (`//<root>/**/.git/**`,
`//<root>/**/.claude/**`, `//<root>/**/.agents/**`, `//<root>/**/.codex/**`,
`//<root>/**/.husky/**`), so a workspace added with `--add-dir` and a nested
`sub/.git` are covered (section 18, Q49, option (a), decided by S103's foreman).

S404 closes A3.2: install holds the catalog mutex through staging and checks the revision again immediately before the pointer rename. A revoke cannot commit between that check and the catalog swap.

**Protected reads** (S63; Q42 closed by S220; Q41: the third rule resolves symlinks). A file in the participant's home folder is as
readable to `claude` as to the participant, and the mod that consumes the
stream reads whatever the agent prints; so the workspace refusals below do
not keep a credential from a mod on their own. Three rules do:

- The host's `--settings=` also denies `Read`, `Glob`, `Grep`, `Edit`,
  `Write` and `NotebookEdit` (so, under the shell grant, the sandbox's reads
  and writes too) on: the watane home's `app/`, `dist/`, `log/`, `net/`,
  `state/`, `folders/`, `generations/`, `catalog.current`, `staging/`,
  `configurations/`, `mods/`, legacy `installed.json` and `toolsets.json`; `~/.claude/**`,
  `~/.claude.json`, `~/.codex/**`, `~/.ssh/**`, `~/.aws/**`, `~/.gnupg/**`,
  `~/.netrc`, `~/.git-credentials`, `~/.config/gh/**`, `~/.docker/**`,
  `~/.kube/**` and `~/Library/Keychains/**`, each as an absolute `//` rule
  after canonicalization, including both spellings of a linked home. No launch can remove them.
- An `allow` rule on `Read`, `Glob`, `Grep`, `Edit`, `Write` or
  `NotebookEdit` (deny rules only narrow) is refused `bad-launch {field: "allow"}`
  unless it has an argument and the argument is a relative pattern (not empty and not exactly
  `*`: Claude Code reads `Read()` and `Read(*)` as the bare `Read`): it does
  not start with `/`, `~` or `//`, and has no `..` segment. A bare name
  (`Read`, `Write`) is refused: it matches every path, so `claude` would read
  or write outside the workspaces without an ask, and the third rule would
  never see it; `Read(**)` is the way to allow the whole workspace.
- An `answer` `allow` to an `ask` whose tool is one of those six and whose
  path input (`file_path`, `path`, `notebook_path`; absent means the
  working folder) is not inside one of the launch's workspaces or its run
  folder, or whose pattern input (`Glob`'s `pattern`, `Grep`'s `glob`)
  starts with `/` or `~` or has a `..` segment, after the
  host resolves it as `claude` would (relative to the workspace, symlinks
  resolved; only a component that does not exist counts as a new name, and
  any other error while resolving, such as a file used as a folder, a loop or
  no permission, refuses it: review r2 of S100, F2.1), is refused `not-allowed-here`; nothing is written to stdin, and
  the ask is denied at its `expires-at`.
  Read as `claude` reads it, fail-closed (S100's adversary; foreman's
  decision): a path input with leading or trailing white space (what
  JavaScript's `trim` removes) or that is not in Unicode NFC is refused, so
  the host never resolves another name than `claude` does; a `Glob` `pattern`
  or `Grep` `glob` holding `{`, `}`, `,` or white space is refused (Claude
  Code splits a `glob` into several and expands braces). The run folder counts
  for `Read`, `Glob` and `Grep` only: an `allow` of `Edit`, `Write` or
  `NotebookEdit` there is refused, so a consumer cannot plant a skill file
  past the `skills` frontmatter rule. The path is checked at the call; a link
  swapped before `claude` opens the file is section 14, Not protected (the
  deny rules of `--settings=` stay the hard limit).

**The run.**

- Fixed arguments: `-p --input-format=stream-json --output-format=stream-json
  --verbose --restricted --strict-mcp-config --system-prompt-snapshot=off
  --setting-sources=` and the host's `--settings=`. The empty `--setting-sources=`
  loads no user, project or local settings file, so the participant's own plugins,
  agents, hooks and allow rules never reach a mod's session; the host's
  `--settings=` is the only settings `claude` reads. Never `--safe-mode`, `--bare`, `--plugin-url`,
  `--worktree`, `--bg`, `--cloud`, `--remote-control`, `--chrome`, `--ide`,
  `--file`, `--betas`, `auto` or a bypass mode (N2, the human, 2026-11-20:
  `auto` stays out).
- Binary: the path from `AccountSource::claude_binary` (19.4), the one the
  participant picked, at or above the minimum version: the first that answers
  `initialize` with `hook_on_failure_supported` and has the protected-path
  symlink fixes (2.1.295 or later). None: the stream ends `no-binary`; too old:
  `version {found, need}`, and a shell start needs 2.1.330 or later, so an
  older one gives `version {found, need: 2.1.330}` (the JSON `{"version": {"found": ..., "need": "2.1.330"}}`); no app: `no-app`.
- Process: its own process group; the pid is recorded in `<home>/runs/pids` with the boot id and its start time (3.1 step 3); the record is removed when the run ends.
  The consent of 19.7 is held first: the host starts the process only then.
- Environment: only `HOME`, `USER`, `LOGNAME`, `LANG`, `LC_*`, `TMPDIR`,
  `SHELL`, a fixed `PATH` (`/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin`), `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`,
  `CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS=1` (without it `claude` writes no `session_state_changed`
  line, so no turn would end, step 6), and
  `CLAUDE_CODE_OAUTH_TOKEN` when the participant set it. The host never reads
  that token. A shell-grant start omits `CLAUDE_CODE_OAUTH_TOKEN` from both
  the version probe and the session process (Q39 b).
- MCP: with an `agent-handle`, `{"mcpServers":{"watane":{"type":"http","url":"http://localhost:<port>/mcp/agent","headers":{"Authorization":"Bearer <token>"}}}}`
  written to a pipe that the child inherits as fd 3 (19.5 for the token); the run adds
  `--mcp-config=/dev/fd/3`. The crate forbids `unsafe`, so the pipe comes in as the child's stderr and
  `/bin/sh -c 'exec "$0" "$@" 3<&2 2>/dev/null' <claude> <arguments>` moves it to fd 3 and
  execs `claude` (the same pid, so the process group, the record in `runs/pids` and the
  kills are those of `claude`; the program path is `$0`, never part of the script). The run
  waits for the handle's consents first, and puts `consent-pending` on the stream once per
  consent that waits; a refused one ends the stream `consent-refused(what)`. A host that
  serves no port ends it `failed`. No handle: no pipe, stderr is `/dev/null`, `claude` is
  started directly. The token is in the pipe and in no argument, item or file.

**The control protocol.**

1. The host writes `initialize`. With `pre-tool-check` it holds
   `hooks.PreToolUse = [{matcher: "*", hookCallbackIds: [<id>], timeout:
   <timeout-s>, onFailure: "block"}]`.
2. With a callback, the answer must hold `hook_on_failure_supported: true` and
   not `hooks_applied: false`; otherwise the host kills the group and ends the
   stream `mismatch(hooks)`. Once this step has passed, the host pushes the item
   `{"type":"initialized","workspace":"<the launch's workspace id>"}` on the
   stream (Folders). The process starts only after the
   workspace consent is held, so `initialized` never comes before it; the
   checked provider relies on that. Before the answer only control lines may come, and none
   is pushed: any other line kills the group and ends the stream `mismatch "init"`, so
   `initialized` is the first item of the run; only the host's `consent-pending` items
   (19.7; one per folder or toolset asked, Folders) can come before it.
3. The `system/init` line must match the launch in tools, MCP servers, agents,
   permission mode (`manual` reads `default`) and plugins (exactly
   `watane-run` and Claude Code's `cc-plugin-*`). Skills are not compared. A
   difference: kill, `mismatch {field}`, the field named as `system/init` names
   it: `tools`, `mcp_servers`, `agents`, `permissionMode`, `plugins`. The lists hold
   names, as strings or as objects with a `name` (Claude Code's `{"name","path"}`
   plugins and `{"name","status"}` servers). Only an entry that the launch did not
   ask for is a difference (a tool not in the launch's `tools`, an MCP server other than the
   host's `watane` of an `agent-handle`, an agent neither in `subagents` nor one of Claude Code's own, another plugin);
   a missing list holds nothing, a missing or other `permissionMode` differs. Every `system/init` line is checked,
   and then passed on as an ordinary line after `initialized`. The first line after the answer
   to `initialize` that is not a control line (`control_request`, `control_response`) must be a
   valid `system/init` (UTF-8, one JSON object, no duplicate key); any other line there, wrapped
   or not, kills the group and ends the stream `mismatch "init"`.
   Claude Code's own agents are the built-in `agentType`s of 2.1.330: `general-purpose`,
   `statusline-setup`, `Explore`, `Plan`, `claude-code-guide`, `claude`, `fork`, `worker`,
   `comment-thread-analyst`, `web-fetch` (`src/agent/claude/init.rs`). Fail-closed: a user's or a
   project's agent, or a built-in one that a later version adds, is `mismatch(agents)`
   until it is named here (validator of S99).
4. Then each stdout line becomes an item:

| Line | Item |
|---|---|
| `control_request` `can_use_tool` | `{"type":"ask","id":<host id>,"tool_use_id":<the request's>,"tool":…,"input":…,"expires-at":<ms>}` |
| `control_request` `hook_callback` (PreToolUse) | `{"type":"check","id":<host id>,"tool_use_id":<the request's>,"tool":…,"input":…,"expires-at":<ms>}` |
|  | (review r1 of S100) An `ask` or a `check` of `Read`, `Glob`, `Grep`, `Edit`, `Write` or `NotebookEdit` also carries `"path":"<absolute path>"` after `input`: its path input (absent: the working folder) resolved as the third rule of Protected reads resolves it (symlinks resolved), taken from the key that tool reads (`Read`, `Edit`, `Write`: `file_path`; `Glob`, `Grep`: `path`; `NotebookEdit`: `notebook_path`); an input that also holds another of those keys gives no `path` (S100's third adversary pass); an absent key means the working folder only for `Glob` and `Grep`, and gives no `path` for the other four (S100's fourth pass: `claude` refuses those inputs, so a workspace-wide scope must not be offered), so the kernel can scope a session allow before it answers (agentic-harness TECHNICAL 9.6 and 15; the H2 wire form, agreed by the deputy on PR #15); a path the host cannot resolve, or that the rule refuses, gives no `path` key. `input` stays as `claude` sent it |
|  | (S100's foreman) The host id is a decimal counter from `"1"` per stream, one count for asks and checks. An ask's `tool` and `input` are the request's `tool_name` and `input`; a check's are its `input.tool_name` and `input.tool_input`; `tool_use_id` is the request's `tool_use_id` for both. A `tool` that is not a string or an `input` that is not an object is answered deny at once and pushes nothing, as a missing `tool_use_id` is |
| a line whose top-level `type` is a watane item type that can share the stream: `ask`, `check`, `ask-resolved`, `initialized`, `wrapped`, `consent-pending`, and the checked provider's `verdict` and `checking` | never passed through (Q36, option 1): the line goes on the stream as `{"type":"wrapped","line":"<the line as a JSON string>"}`, so that no `claude` line can pass as a host item |
| a line that is not UTF-8, is not one JSON object, or has a duplicate top-level key | `{"type":"wrapped","line":"<the line as a JSON string>"}`, the bytes decoded with U+FFFD for the invalid ones |
| `control_cancel_request` | never pushed. When its `request_id` is that of an open ask or check, the host closes it with `ask-resolved {by: cancelled}`; any other cancel does nothing (S100's foreman) |
| any other line | the line unchanged |

   `expires-at` is on the host's clock: for an ask, the push time plus 10
   minutes; for a check, the push time plus the hook's `timeout-s`. A
   `control_request` whose `tool_use_id` is missing, not a string, or empty is
   not passed as an ask or check: the host answers it deny at once and pushes
   nothing for it. The host's `id` of an `ask` or `check` is unique on its
   stream and never reused. The host builds each `ask` and `check` item from
   its own parsed value and serializes it itself; it never copies bytes of a
   `claude` line into an item, so no `claude` line can pass as a host item. An
   ask or check closes with one item, built by the host as well:
   `{"type":"ask-resolved","id":"<the id of the ask or check>","by":<by>}` (the key is `id`, as agentic-harness TECHNICAL 4.5 and 9.4 read it; review r1 of S100), with
   `by` one of: `answered` (a `claude-session.answer` was written, and the item
   also carries `"outcome":"allow"|"deny"|"none"`, the answer the host sent to
   `claude`; `none` only for a check, Q35); `expired` (an ask that the host
   denied at its `expires-at`, step 5; or a check that reached its
   `expires-at`: the host closes it, and writes nothing to stdin for it);
   `cancelled` (`claude` sent a `control_cancel_request` for it, or the
   consumer's `interrupt` ended its turn, step 5). Each ask or
   check gets exactly one `ask-resolved`, and a later answer to it is
   `unknown-ask` (Q36).
5. Writes to stdin are only these; after `initialize`, none is written until the answer to it has passed step 2 (not until `system/init`), then they go in queue order, and none if step 2 fails:

| Operation | Written | Rule |
|---|---|---|
| `say` | a `user` message with the content | refused `slash-command` when the first text block's first significant character has an NFKC form starting with `/`; the prefix skips every character that JavaScript's `trim` removes (so also U+FEFF) and every character of the Unicode categories Z, Cc and Cf (so also U+200B), not Rust's `char::is_whitespace` alone (S64) |
| `compact` | a `user` message `/compact` | – |
| `answer` to an ask | `control_response` `{behavior: allow, updatedInput}` or `{behavior: deny, message}` | `none` refused `not-allowed-here`; `allow(none)` sends the original input; a changed input only for `AskUserQuestion` and `ExitPlanMode`, else refused `not-allowed-here` |
| `answer` to a check | `{}` for `none`; `{hookSpecificOutput: {hookEventName: PreToolUse, permissionDecision: deny, permissionDecisionReason}}` for `deny` | `allow` refused `not-allowed-here` |
| `interrupt` | `control_request` `interrupt` | first, a deny (`message` `interrupted`) for each open ask of the stream, nothing for an open check; each open ask and check then closes with `ask-resolved {by: cancelled}`, in the order they were pushed, before the stream's next item (S100's foreman) |

   An ask the host has not had answered at its `expires-at` is denied (written
   as the deny above) and closes with `ask-resolved {by: expired}`. A check
   that is not answered at its `expires-at` is closed with `ask-resolved
   {by: expired}` and nothing is written to stdin for it. A second
   answer, or an answer to an ask or check that is closed, is `unknown-ask`.
   No ask or check is opened before the `system/init` line has passed step 3
   (review r1 of S100): a `can_use_tool` or `hook_callback` that comes before it is
   answered deny at once and pushes nothing. Before the answer to `initialize` has
   passed step 2 nothing is written to stdin, so the deny for a request that comes
   then is queued and written first, before any other line, once step 2 passes; if
   step 2 fails, the stream ends and nothing is written (review r2 of S100, F2.8; the
   deputy's ruling). An ask or check whose `expires-at` has
   come is closed at that instant, whether or not the host's sweep has run: an
   `answer` at or after it is `unknown-ask` at the call, and one whose apply comes at
   or after it writes nothing (the expiry's deny, for an ask, is written once). A
   `control_cancel_request` or an `interrupt` that acts at or after an ask's or
   check's `expires-at` finds it expired first: the ask gets its single expiry deny
   and `ask-resolved {by: expired}`, never the interrupt's deny or `cancelled`
   (review r2, F2.2). An
   `ask-resolved {by: answered}` is pushed only after its line was written to
   `claude`'s stdin; a write that fails (stdin closed) pushes no `answered`, and
   the stream ends as the process does. The end of a run is bounded (review r2,
   F2.3 and F2.4): once `claude`'s stdout reaches its end, the host waits at most
   2 s for the process to exit and then kills its group; it then closes the
   writer's queue and waits at most 2 s more for the stdin writer. The host's write
   end of `claude`'s stdin is non-blocking: a write that finds the pipe full waits for
   room in short slices and gives up at that second bound, so a stray process that
   keeps the pipe open cannot hold the writer. The bound is checked before every
   write call, whatever the last one returned (a partial write, `EINTR`, the next
   queued line), so no write starts after it (review r3, F3.1). If the host cannot
   make its write end non-blocking, the start ends `failed("stdin")` before any line
   is written (fail closed). The `ask-resolved` items that close asks and checks are
   host items, few and small (one per ask or check), and wait on neither the stream
   nor a budget: they go on the stream past its in-flight limit, in order, and the
   bytes of each (128, the most one can take) are reserved in the origin and host
   budgets when its ask or check opens, which is refused `full` when item and reserve
   do not fit; the close takes the reserve, and the stream's end frees what is left.
   So the end of a run never waits on a consumer that stopped reading or on a budget
   (review r3, F3.2). The budget check, the enqueue and the reserve of an ask or
   check are one step under one lock: a stream that ends meanwhile takes nothing
   from the budgets. While an ask or check is open, the input the host keeps of it
   counts against its origin client's and the host's byte budgets, beside its close
   reserve, and is freed when it closes or the stream ends; at most 64 asks and
   checks are open on one stream at a time, and a `can_use_tool` or `hook_callback`
   past that is answered deny at once and pushes nothing (fail closed; S100's sixth
   adversary pass). One whose item, close reserve and kept input do not fit those
   budgets is not denied: its open fails `full` and the run stops reading `claude`
   until it fits, as every host push waits (19.2, In flight); the lag clock bounds
   that wait, so a stream whose budget stays held ends `lagging` (19.2, Lag clock).
   A refusal and its wake come from the one admission check (review r6, F6.1 and
   F6.2; review r7, F7.1: the scan calls the same function as a retry with the
   same arguments, the stream's own pending items and bytes included, so the two
   cannot disagree; the deputy's ruling): whether a waiting producer is woken is decided by
   that check, run under the same lock, on the current pending bytes of every chain
   in flight, against both the origin's and the host's budget, so a woken producer's
   retry is admitted. The scan's admission answer equals a retry's for every state; the
   19.2 In flight rule (`ready` once the stream is below half) then gates the wake. A stream's refusal and lag state change only when a push to it
   commits (its refusal then clears and its lag clock stops); a tentative push in a
   chain that rolls back leaves them exactly as they were. A host close item
   (`ask-resolved`) is no producer push: it neither clears a refusal nor stops
   the lag clock. When the check cannot run at once because the chains gate or a
   chain's log is held, the wake is owed, not dropped: the hub's own worker runs
   the check as soon as it can take the gate (holding no other lock first), so a
   drained stream's producer is woken within that wait, never only at the
   holder chain's end (review r6, validator). A close and a chain's end
   (commit or rollback) run that check for the waiting producers (review r5 and r6). The input an open ask or check keeps is held as the bytes of its JSON
   text, not as a parsed value, and counted by that length, so the count is what
   the host holds; it is parsed again when needed (S100-CAP). When `claude` exits,
   the waiter kills what is left of its group while the exited process is not yet
   reaped (its pid still held), clears the recorded group, and only then reaps it;
   every other kill of the group (`stop()`, the end of the run) goes through that
   record under one lock, so no kill follows the reap and a pid reused since is
   never killed (S100-CAP). The same holds for the version probe (`claude
   --version`): its group is killed, if at all, before its child is reaped, never
   after (S100-CAP, item 5).
   Every line the writer reported written
   has its `ask-resolved {by: answered}` pushed before `ended`; a write that did not
   complete (failed, or given up) pushes none, and none is pushed after the stream
   ended. No thread of the run outlives the bounds, but for the one that reaps
   `claude` if the process is still not reaped 2 s after its group got SIGKILL (a
   process stuck in the kernel).
   The checks of an `answer` are made at the call against the asks open then
   (`unknown-ask` for an id that is not open on `s`); one that closes between the
   call and its apply (expired, cancelled, a second answer applied first) writes
   nothing and pushes nothing more. An ask's `permission_suggestions` and every
   other field of `claude`'s request but `tool_name`, `input` and `tool_use_id`
   stay out of the item; an `allow` never carries `updatedPermissions`.
   The items for a close are those of step 4. Nothing else is ever written: no
   `apply_flag_settings`, `mcp_set_servers`, `set_permission_mode`,
   `updatedPermissions` or second `initialize`.
6. A turn is over when `claude` reports itself idle, not at the first
   `result`.
   That line is `{"type":"system","subtype":"session_state_changed","state":"idle"}`;
   the host passes it unchanged, as it does the `session_state_changed` lines `claude` writes
   before its `init` (state `running`), which are no init mismatch. `claude` writes them only with
   `CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS=1` in its environment (Environment, above), and dev's
   `fake-claude` likewise.

**Wire shapes** (Claude Code's stream-json, as S99 builds them; dev's
`fake-claude` checks the same). `initialize`:
`{"type":"control_request","request_id":"<id>","request":{"subtype":"initialize"}}`
(with `hooks` when the launch has `pre-tool-check`); its answer
`{"type":"control_response","response":{"subtype":"success","request_id":"<id>","response":{…}}}`.
`say`: `{"type":"user","message":{"role":"user","content":"<text>"}}`;
`compact`: the same with the text `/compact`; `interrupt`:
`{"type":"control_request","request_id":"<id>","request":{"subtype":"interrupt"}}`;
the host's answer to a control request of `claude`:
`{"type":"control_response","response":{"subtype":"success","request_id":"<its id>","response":<body>}}`,
with the body `{"behavior":"deny","message":"…"}` for a deny.

**Argument order and details as S99 built them.** `-p ...` (the fixed arguments),
`--settings=<json>`, then `--add-dir=` per extra workspace, then one flag per launch
value in the order of the table: `--model=`, `--fallback-model=`, `--effort=`,
`--system-prompt=` or `--append-system-prompt=`, `--tools=`, `--allowedTools=`,
`--disallowedTools=`, `--permission-mode=`, `--permission-prompts=none`, `--agents=`
(one JSON object keyed by name), `--json-schema=`, `--max-turns=`, `--max-budget-usd=`,
the session flags, `--no-session-persistence`, `--include-partial-messages`, and last
`--plugin-dir=<run folder>/watane-run`. `--tools=` always goes out, empty when the launch
names no tool, because `claude` has every built-in tool without it; at `subagent-depth`
0 `Task` is dropped from it. The program is started with `process_group(0)`; the workspace
sets `unsafe_code = "deny"`. `watane-log-windows-fs` allows its Windows FFI.
The app crate has its own lint table without `unsafe_code`; review confines
its `unsafe` to the test driver (spec/TECHNICAL 2; app/TECHNICAL 10). Host kills a group
with `rustix::process::kill_process_group` (SIGKILL), only for a pgid above 1
(review r3, F3.6). A line over 4 MiB
ends the stream `failed`. `claude-code-shell.start` requires a `sandbox` object
with `enabled: true` and optionally `network.allowedDomains` (at most 64 plain
domain names). It refuses unknown and host-owned settings. The host enables
the sandbox and its outside-working-directories read block, requires the
sandbox to be available, and disables unsandboxed commands.
The shell run uses no permission prompt tool: `ask: true` is refused at launch.

**The session functions.** `claude-session.say`, `answer`, `interrupt` and
`compact` act on host stream `s` of a `claude-code` start; the caller must be
the stream's consumer, else `not-yours` (`unknown-stream` for an unknown or
ended id). Each is a request (19.6): applied after the call chain commits, so
a call that is rolled back, deferred or failed, writes nothing to stdin. The
checks of the table above are made at the call.

**Folders.**

- Run folder `<home>/runs/<random>/`: the plugin folder `watane-run`. Deleted
  when the stream ends; all of `runs/` is deleted at open, after the recorded
  process groups are killed (3.1 step 3).
- Scratch workspace `<home>/scratch/<random>/`, named by the host, owned by
  the origin client; a mod sees its id. It asks no consent: no participant
  folder is in it. Decided by S99's foreman (agentic-harness TECHNICAL 4.6
  left it open; no WIT change, so cheap to undo):
  - **Made by the launch.** `workspace: "scratch"` makes a new one when the
    start applies (19.6), before the process starts: 128 random bits as 32 hex
    chars, the folder created mode 0700. Its id is `scratch:<32 hex>`.
  - **Seen in `initialized`.** Every `claude-code` stream's `initialized` item
    names the launch's workspace: `{"type":"initialized","workspace":"<id>"}`,
    so the mod learns a new scratch id there.
  - **Held across a resume.** A later launch names it as `workspace:
    "scratch:<32 hex>"` (or in `extra-workspaces`). The owner is kept in host
    state (the `scratch` table of 7: the id to the origin client's identity),
    so it survives a restart. An id that is unknown, malformed or owned by
    another identity is `bad-launch {field, reason}` at the call; at apply the
    host checks again, and a folder or row gone since ends the stream `gone`.
  - **Lifetime.** A scratch workspace outlives its stream and its process. The
    `remove` of its owner (4.4) deletes its rows and its folders; nothing else
    does. A start checks that its stream is not stopped after the version probe and before
    each step that makes a folder, a row or a process. It checks once more after it made a
    new scratch folder and its row; if stopped, it deletes that one folder and that one row
    (never the owner's other rows) and the stream ends `gone`. A preview's home goes with
    the preview.
  - **Picked folders** come with the workspace consent (stage A3, S103). A
    `workspace` or `extra-workspaces` value that is not a scratch value is an
    absolute path. At the call the host resolves it (canonical, symlinks resolved,
    it must exist and be a folder) and checks it against the refusals of "Picked
    workspace" below and against Unicode NFC (a canonical name not in NFC is
    refused, fail-closed: S100's adversary); any failure is `bad-launch {field,
    reason}`. The workspace id is that canonical path, and `initialized` names it.
    At apply (19.6), after the version probe and before the run folder, the
    process or any scratch row, the host checks each picked folder of the launch
    against the origin client's consents `Workspace {via, folder}` (`via` the
    identity of the starting mod), resolving it again; a folder whose canonical
    path changed since the call ends the stream `gone`. For each one not held it
    pushes `{"type":"consent-pending","what":"workspace:<via>:<folder>"}` once
    and asks `Confirm::consent` (19.7), one folder at a time in launch order;
    `Granted` is stored and the next is checked; `Refused`, a dropped answer or
    600 s ends the stream `consent-refused("workspace:<via>:<folder>")` and no
    process starts. After the last answer the host resolves each folder once more
    (an answer may take minutes); a changed one ends the stream `gone`, and the
    consent just stored stays. So `consent-pending` items, when any, come before
    `initialized`, which stays the first item of a run.
  - **Sessions are the origin client's** (section 18, Q50, option (a), decided by
    S103's foreman). The host keeps the session ids each origin client's runs
    reported (the `sessions` table of 7: the `session_id` of each `system/init`
    line, to the origin client's identity, written when step 3 of the control
    protocol passes). `session {resume | fork}` with an id that the table does not
    hold for the origin client is `bad-launch {field: "session", reason}` at the
    call and ends the stream `gone` at apply; `session {new: uuid}` with an id
    the table holds for another identity is refused the same way. `remove` of an
    identity deletes its rows.
  - Whether one session can read another's scratch or run folder is section
    18, Q40, still open. Mods see only ids, so moving the folders (Q40 b)
    changes no interface.
- Picked workspace: canonical, symlinks resolved. Refused: `/`, the home
  folder, the watane home and its ancestors, `~/.claude`, `~/.codex`, `~/.ssh`,
  `~/.aws`, `~/.gnupg`, `~/.config/gh`, `~/.docker`, `~/.kube`,
  `~/Library/Keychains`, the run and scratch trees, and any folder inside one
  of these (the watane home, the credential folders just named, `runs/`,
  `scratch/`); each credential folder is compared in both spellings, as named
  under `$HOME` and canonical (a `~/.ssh` that is a link to `~/dotfiles/ssh`
  refuses both: S103's adversary); compared without case on a
  case-insensitive file system.

## Not designed yet

Nothing beyond the entries of the sections above.
