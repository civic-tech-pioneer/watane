---
id: D001
date: 2026-11-28
rung: 2
trigger: door-C
door: [C]
docs: [host/TECHNICAL.md#8.2, agentic-harness design/TECHNICAL.md#2.1, agentic-harness design/TECHNICAL.md#15, agentic-harness design/TECHNICAL.md#14]
blind_agree: true
rounds: 0
codex: local
outcome: concluded
human: pending
---

Raised by S172's build team (BLOCKED S172, PR #145): watane's `/call` takes `connection` from its JSON body, against the accepted S151-H clause "binds to the transport that opened the connection, never taking it from a request on another".

# Question

How must the watane host make `caller.connection()` (the id of the page connection a call chain started on) trustworthy, given that today a page's calls (`POST /call`) and its event stream (`GET /events`) are separate HTTP requests and `/call` takes the connection id from its JSON body?

## Clauses, verbatim

agentic-harness design/TECHNICAL.md 2.1 (lines 241-246):
characters of the base32 (RFC 4648, upper case, no padding) SHA-256 of the
connection id, which the host derives from the connection it bound the
question to, never from the caller's words; `caller.connection()` gives the
kernel the same id, so `manage.open` returns the same code (9.10).

`caller.connection()` (accepted S151-H, 2026-11-28; watane implementation pending) returns the id of the page
connection the chain carries (watane host 8.2) when the caller is `page`,
and `none` otherwise; a pure read, no grant. The host makes the id (at
least 128 random bits), never reuses it within a boot, and binds it to the
transport that opened the connection: a call on one connection never
carries another's id. The kernel binds the manager's
lease to it (9.10), so a second page connection of the kernel, a loopback
client acting as the page among them, holds no lease it did not ask for.

agentic-harness design/TECHNICAL.md 15, the accepted S151-H row (line 3098), its last part:
"... and `caller.connection()`, the chain's page connection id for a caller `page` (8.2), which the host makes (at least 128 random bits), never reuses within a boot, and binds to the transport that opened the connection, never taking it from a request on another; dev 19.9 gains a fake answer for each (granted or refused) for previews and tests (2.1, 8, 9.10)."

agentic-harness design/TECHNICAL.md 14, boundary "The console has no power a client lacks" (line 2994), part:
"the profile manager in the same page reads and proposes only on a lease the participant opened in the app, bound to its page connection, and each change and each allowance takes effect only on the host's answer to a question about exactly it (9.10, \"The manager's authority\"), so a script in the page or a loopback client acting as it can raise questions, never answer one"

watane host/TECHNICAL.md 8.2 (POST /call), part:
"body is {\"fn\": \"<interface>.<function>\", \"args\": <object, array or null>} and, step 11, optionally \"connection\": \"<32 hex chars>\"; no other field"
"Origin is exactly http://<local>.localhost:<port> | 403 forbidden"
"`connection` is the id of one `/events` connection of this same mod origin (8.4). The host keeps it as the chain's page connection, never as a caller field: it makes that connection the consumer of a stream that a mod opens in the chain (19.2). An id that names no live connection of this origin is ignored (a stream open then fails `not-yours`), so a reconnect never fails an ordinary call."

## Door, Fit, Kind
Door: C (a public interface: the page HTTP API that every mod page uses through /watane.js; a security boundary, consent 14). Any option that weakens the accepted check is Door H.
Fit: follows 2.1 and 15 (the bind clause); host 8.2 today contradicts "never taking it from a request on another".
Kind: judgement (how much the literal binding adds over a 128-bit id known only to its opener) with a fact underneath (who can learn a live id).

## Drivers
- the lease and the manager's authority are bound to a page connection (14, 9.10);
- a script in the page or a loopback client acting as it must not answer questions (14);
- the page API is public; a change costs every page and /watane.js (host 8.2, 8.4);
- a reconnect must not fail an ordinary call (host 8.2).

# Claude's blind position (written before reading Codex's)

Options:
- A. One transport: calls travel on the same server-owned connection as events (e.g. a WebSocket, or calls sent over the events channel), so the host reads the connection from the transport, not from a body. Changes: host 8.2/8.4, /watane.js, app page, tests. Door C. + meets 15 literally; + no bearer secret in JS. - public API change and more work now; - reconnect semantics must be re-specified.
- B. Keep /call; add a per-connection call secret (at least 128 bits) that /events delivers only on its own stream; /call carries it and the host maps secret -> connection. Changes: host 8.2/8.4, /watane.js; 15's wording ("binds to the transport ... never taking it from a request on another") narrowed to "only a request that proves it holds that connection's secret". Door C, arguably H (a changed accepted clause). + small; + same knowledge model as today's id. - a bearer token is transferable within the origin; - the human's literal words change.
- C. Change nothing in watane; reword 15 to accept a caller-supplied live id of the same origin (today's 8.2). Door H (weaker literal check). + no work. - a loopback client that learns an id acts on another tab's lease.

Choice: A. The id is the lease's anchor (14, 9.10), and the human accepted the transport binding in words (S151-H). B keeps a bearer token whose transfer the spec cannot see; C weakens an accepted check. A's cost is a one-time API change at step 11, before any client depends on agent-access.
Strongest con of A: it changes the public page API for every mod while only agent-access needs the binding; reconnect must be redefined so ordinary calls still never fail.

# Codex's blind position (verbatim, codex exec read-only)

**I would use one bidirectional page channel and derive `caller.connection()` from the host’s channel object.** A client-supplied id would never select the connection identity used for a manager lease.

One evidence qualification: the local `design/TECHNICAL.md` predates the quoted S151-H additions. I treat your supplied clauses as authoritative.

The current implementation establishes a weaker fact: the supplied id names a live connection belonging to this mod origin. [`pages.rs`](/Users/merlijn/Documents/local-projects/watane-mods/watane/host/src/pages.rs:66) accepts it from JSON; [`runtime/call.rs`](/Users/merlijn/Documents/local-projects/watane-mods/watane/host/src/runtime/call.rs:421) checks page caller, liveness and mod ownership. Neither proves that the request came from that connection’s opener.

Who can learn an id matters. `/events` sends its newly allocated id to its reader; opening another `/events` does **not** reveal an existing connection’s id. However, “known only to its opener” needs qualification: page JavaScript handles it, `/watane.js` transmits it, and reconnect notifications expose ids to handlers. A script already executing in the approved page can also use that page’s `watane.call`. These follow from [`watane.js`](/Users/merlijn/Documents/local-projects/watane-mods/watane/host/src/watane.js:15). A raw loopback client can supply `Origin`, but that alone does not reveal somebody else’s id. Browser origin checks do not authenticate native clients. [RFC 6455 §10.1](https://datatracker.ietf.org/doc/html/rfc6455#section-10.1)

1. **Keep the current bearer-id association.**

   **For:** This preserves host 8.2–8.5, the existing helper and reconnect behavior. With 128 random bits and no disclosure, guessing another connection’s id is infeasible. A loopback client opening its own stream receives its own id and therefore gains no previously approved lease. Those facts support much of the intended separation in 2.1 and 9.10.

   **Against:** Possession remains sufficient to impersonate that connection. If another requester learns the id, today’s checks accept it. Consequently this does not satisfy the explicit promise that one connection never carries another’s id, particularly section 15’s prohibition on taking it from another request. Randomness prevents guessing; it does not establish provenance.

   This is the apparent document-free option, but only operationally. Presenting it as satisfying S151-H would silently reinterpret the accepted check. Explicitly choosing bearer semantics instead would require the human decision described by Door H. The evidence does not establish an existing victim-id disclosure exploit; the contractual mismatch nevertheless exists.

2. **Carry calls and events over one bidirectional channel. My choice.**

   The host allocates an id when it accepts the channel, stores it on that channel’s server-side object, and attaches that object’s identity to every incoming call chain. Calls contain function, arguments and correlation information; they cannot nominate another channel’s identity. WebSocket provides the required two-way communication. [RFC 6455 §1.1](https://datatracker.ietf.org/doc/html/rfc6455#section-1.1)

   **For:** This directly implements 2.1 and 15. Even knowing another id does not let a second connection carry it. The host computes the question’s code and supplies `caller.connection()` from the same authoritative record. Existing chain propagation must preserve that record, while the import still returns `none` for non-page callers.

   **Against:** This changes the public wire API, host documentation and `/watane.js`, and requires reconnect, response correlation, limits and backpressure work. Page source using `watane.call` and `watane.on` can retain those APIs, so the migration need not require every page author to rewrite their application.

   Reconnection creates a fresh identity and requires a fresh manager lease. Ordinary connection-independent calls must remain usable: retain an unbound HTTP path if needed, while manager operations refuse absent authority. Do not automatically replay calls with uncertain outcomes. Enforce boot-wide nonreuse explicitly; random generation alone is probabilistic.

3. **Keep separate requests, but authenticate their association.**

   Establish a per-connection key through a handshake, then require proofs covering each call’s exact contents and a nonce or sequence number. The public connection id becomes a lookup hint, insufficient by itself.

   **For:** This preserves the HTTP/SSE architecture while preventing an id-only theft from transferring authority. It could meet a requirement for an authenticated *logical* connection.

   **Against:** It introduces key establishment, replay protection, canonicalization and reconnect complexity. A second bearer secret merely relocates the same weakness. Shared origin cookies do not distinguish page connections. Most importantly, separate authenticated requests still require resolving what the literal “transport” and “request on another” clauses permit. This needs documented protocol changes and an explicit interpretation; it is not a document-free implementation of the quoted wording.

No completed implementation can preserve both contradictory contracts unchanged. Deferring the manager feature and failing closed until the host work lands is a genuine no-document interim option, supported by “implementation pending,” but does not deliver the feature.

**The question is mostly fair, with two loaded elements.** It fairly identifies a real mismatch and includes migration cost. However, literal transport binding is already an accepted requirement; deciding whether it adds enough security to justify its cost is a separate reconsideration. Also, separate HTTP requests do not inherently preclude trustworthy logical binding. The fair comparison distinguishes contractual compliance, demonstrated attack paths, and additional protection after an id leaks.

Finally, none of these transports authenticates human intent. Section 14’s decisive protection remains app-only answers to exact questions. Connection binding isolates leases; it cannot make scripts inside an approved page trustworthy.
# Tree

Q: how the host makes caller.connection() trustworthy (frame above)
A one bidirectional page channel; the host takes the id from its own channel object. changes: host 8.2/8.4, /watane.js, app page, tests. door: C. undo: a later API change, costly once clients depend on it.
  + meets 2.1 and 15 literally [both, the clauses; diagnostic: yes]
  + knowing another id does not let a second connection carry it [codex, RFC 6455 1.1; diagnostic: yes]
  - public wire API change, reconnect, correlation, backpressure work [both] status: accepted cost (step 11, before any client depends on agent-access; watane.call/watane.on keep their shape)
  - reconnect must not fail ordinary calls [claude, host 8.2] status: rebutted by codex (keep an unbound HTTP path for ordinary calls; a reconnect gets a new id and needs a new lease)
B per-connection secret or signed calls over separate requests. door: C, arguably H. undo: moderate.
  + keeps HTTP/SSE [both] - a second bearer secret relocates the weakness; the literal clause still needs reinterpreting [codex] status: open
C keep today's bearer id (no watane change). door: H (an accepted check reread). 
  + 128 random bits are not guessable; another /events stream does not reveal an existing id [codex, pages.rs, call.rs, watane.js] - possession suffices; contradicts 15 [both] status: open
Positions: blind: claude A, codex A; r1: not run (blind agreement); r2: -

# Six conditions
1. same option: yes (A, blind).
2. changes named: yes (none).
3. diagnostic cons against A rebutted or accepted: yes (API cost accepted by both; reconnect rebutted).
4. keeps every VISION clause, no Door H: yes.
5. deciding facts backed by the repository: yes (codex read pages.rs, runtime/call.rs, watane.js).
6. each option steelmanned by a side that did not choose it: yes (codex for B and C; claude for B and C).

# Outcome
Concluded at rung 2: A. Ruling to S172: caller.connection() comes only from the transport the call arrived on, never from a body field; an ordinary call without that channel keeps working with connection none (manager operations then refuse); a reconnect gets a new id and needs a new lease; /watane.js keeps watane.call and watane.on. How is the build team's; it writes host 8.2/8.4 with spec-change. Listed first in the next report to the human (Door C).
