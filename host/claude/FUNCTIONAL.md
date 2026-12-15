# host claude: functional specification

What the claude capability of `host` does: running Claude Code for a mod: the launch grammar, the process, its input and output, and the protected files. It offers a Claude Code session to a mod that holds the grant.
Ids keep their `HOST-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Fixtures are in TECHNICAL 13.1.

## 2. Requirements

### 2.1 Claude Code (serves V3, V5)

- **HOST-F-66** The host must start `claude` only for a mod that holds the grant `claude-code` or `claude-code-shell`, with a launch document that parses to the closed grammar, with arguments it fixes, and with a workspace consent held; a value outside the grammar must be refused `bad-launch` naming the field. Traces: F-AGENT-8.
- **HOST-F-67** The host must refuse a `say` that begins with `/`, an `answer` of `allow` to a check, and a changed input for any tool but `AskUserQuestion` and `ExitPlanMode`, and must write nothing else to `claude`'s stdin. Traces: F-AGENT-8.
- **HOST-F-71** In a preview, the host must never run the participant's `claude` and must refuse both accounts: a Claude Code start must run only the fake program the preview was given, else end `no-binary`. Traces: W5, AGT-F-31.
- **HOST-F-74** The host must keep the participant's credentials (the watane home's catalog generations, configurations, account and data files, Claude's and other tools' login files) out of reach of `claude`'s file tools and sandbox, must refuse a file-tool `allow` rule that is bare or not relative, and must refuse an `allow` answer to a file tool whose path or pattern reaches outside the launch's workspaces. Traces: F-AGENT-5, F-AGENT-7.

## 3. Scenarios

- **HOST-S-57 Launch** (HOST-F-66, 67). Given a mod with `claude-code` granted and a
  launch with `"mode":"auto"`, `start` fails `bad-launch {field: "mode"}`; the
  same launch with an `allow` of `Bash(python3:*)` fails `bad-launch {field:
  "allow"}`; without the grant the call fails `not_granted`. With `fake-claude`
  (dev 18), `say` of `"/compact"` fails `slash-command`; an `answer` `allow` to
  a check fails `not-allowed-here`; `fake-claude`'s recorded stdin holds no
  other line than the ones written for each accepted call.
  A launch with `"ask":true` gives `--permission-prompts=host
  --permission-prompt-tool=stdio`; a `pre-tool-check` of 4 or 121 seconds fails
  `bad-launch {field: "pre-tool-check"}`, and one of 5 to 120 puts the PreToolUse hook in
  `initialize`. A `can_use_tool` for `Read` with `{"file_path":"a.txt"}` and `tool_use_id`
  `t1` becomes the item
  `{"type":"ask","id":"1","tool_use_id":"t1","tool":"Read","input":{"file_path":"a.txt"},"path":"<workspace>/a.txt","expires-at":<ms>}`
  (a file tool's ask or check carries the path it reaches, symlinks resolved: `link.txt`, a link to
  `real.txt`, gives `<workspace>/real.txt`; a refused path gives no `path`);
  `answer` `allow(none)` writes the `control_response` with `updatedInput` and the stream
  gets `{"type":"ask-resolved","id":"1","by":"answered","outcome":"allow"}`; a second
  `answer` fails `unknown-ask`; no written line holds `updatedPermissions`.
- **HOST-S-63 Protected reads** (HOST-F-74). The protected watane-home set includes the active `generations/` catalog, `catalog.current`, `staging/`, `configurations/` and legacy `installed.json`, in both spellings of a linked home. A launch with `allow`
  `Read(//<home>/app/accounts/openai.json)`, `Read(~/.claude/**)` or
  `Read(../x)` fails `bad-launch {field: "allow"}`; `Read(src/**)` passes.
  The `--settings=` file that `fake-claude` records holds the deny rules
  `Read(//<home>/app/**)` and `Read(//<HOME>/.claude/**)`. When
  `fake-claude` sends a `can_use_tool` for `Read` with `file_path`
  `<home>/app/accounts/openai.json`, or `Grep` with `path` `<HOME>/.ssh`,
  then `answer` `allow(none)` fails `not-allowed-here` and the recorded stdin
  holds no `control_response` for it; the same ask with `file_path`
  `<workspace>/a.txt` is answered.
  The same refusal holds for a `Glob` with `pattern` `/etc/*` or `../x`, for `Read` of
  `<workspace>/link` where `link` is a symlink to a file outside the workspace, for a path
  through a symlinked folder, and for a path to a file that does not exist yet under such a
  folder; the ask stays open and is denied at its `expires-at`.
- **HOST-S-100 Asks that end** (HOST-F-67). With a test clock: an unanswered ask at its
  `expires-at` gets the deny written to `fake-claude`'s stdin and the item
  `{"type":"ask-resolved","id":"1","by":"expired"}`; an unanswered check at its
  `expires-at` gets the same item and nothing on stdin; an `answer` after either is
  `unknown-ask`. A `control_cancel_request` for an open ask gives
  `ask-resolved {by: "cancelled"}`, is never pushed, and a later `answer` is
  `unknown-ask`; one for an unknown request id pushes nothing. With an ask and a check
  open, `interrupt` writes the deny (`message` `interrupted`) for the ask and nothing for
  the check, then the `interrupt`; the stream gets `ask-resolved {by: "cancelled"}` for
  both in the order they were pushed; a later `say` is written and the stream is not
  ended. A `claude` line typed `ask`, `check` or `ask-resolved` is `wrapped` and opens or
  closes nothing.
- **HOST-S-64 Lookalike bytes** (HOST-F-67, 69). `say` of `"\u{FEFF}/skill"`,
  `"\u{200B}/skill"` and `"\u{00A0}/skill"` each fail `slash-command`, and
  the recorded stdin holds no `user` line for them. An `https-stream.start`
  with the header `host`, `authorization`, `PROXY-AUTHORIZATION`, `:authority`, or one that
  the host's client sets itself (`Content-Length`, `Transfer-Encoding`, `Accept-Encoding`; 19.4)
  fails `forbidden-header`, and the scripted server counts no request.
- **HOST-S-67 Bare file-tool allow** (HOST-F-74). A launch with `allow` `Read`,
  `Write`, `Edit`, `Glob`, `Grep` or `NotebookEdit` (no parentheses) fails
  `bad-launch {field: "allow"}`; `Read(**)` passes. When `fake-claude` sends a
  `can_use_tool` for `Glob` with no `path` and `pattern` `../../.ssh/*`, or
  `pattern` `/etc/*`, then `answer` `allow(none)` fails `not-allowed-here` and
  the recorded stdin holds no `control_response` for it; `pattern` `src/*.rs`
  is answered.
