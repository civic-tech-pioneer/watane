# app consent: technical specification

How the consent capability of `app` works today: the grant words, the consent window, the broker and its requests, the consent mark, and the requests of a managing mod. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `app` (4, 5.2, 6, 17), so a `TECHNICAL n.m`
citation anywhere in `app` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 4. Grant words

Realises: F-APP-5, APP-F-19, APP-F-22, APP-F-70, APP-F-77, APP-F-84, APP-F-93

`words::grant_line` renders each `Grant` of `pkg`:

| Grant | `kind` | `text` |
|---|---|---|
| storage | `storage` | `Keep its own data on this device` |
| network, host `{host}` | `http` | `Send data to {host} and receive from it; requests can carry your data there` |
| network, any HTTPS host | `http_any` | `Send data to any HTTPS host this mod chooses and receive its response. This broad access can expose your data to any site. Prefer a gateway mod that sends only to the hosts you need.` |
| picked folder | `picked-folder` | `Read, change and delete files in one folder watane makes for this mod. Withdrawing access keeps its files. Removing the mod with Delete its data deletes them.` |
| followed keys | `followed-keys` | `Read the public keys and web locations of the channels you follow, including the publisher of each mod you installed. This tells it whom you follow and whose mods you use.` |
| followed read (P21) | `followed-read` | `Read public files from web locations you explicitly followed, except compromised channels. Local and private network addresses are blocked. The file names this mod requests can carry your data to those locations. Its requests tell the mod and those hosts whom you follow; the mod may share what it reads.` |
| identity signing (P17) | `identity-sign` | `Ask you to sign bytes this mod chooses with your identity. Each signature needs a separate yes. Anyone given a signature can show that you signed those bytes, even after you remove this grant. This mod can also read your public key.` |
| call of `{interface}` from `{provider}` | `call` | `Call {interface} of {provider}` |
| environment prefix `{prefix}` | `env` | `Read environment variables whose names begin with {prefix}. Values may contain private data and can be kept or shared by this mod.` Add ` Also granted to {other mods}.` only when one or more other installed mods hold an overlapping granted prefix. |
| subscription to `{interface}` of `{provider}` | `subscribe` | `Receive the {interface} events of {provider} and answer its requests`, because one subscription also answers its collects (W34) |

Two more rows follow the manage row of 17.2, the grants to start
Claude Code (agentic-harness 8; 19.2). Their words are fixed text: they name
no interface, host or provider.

| Grant | `kind` | `text` |
|---|---|---|
| claude-code | `claude-code` | `Can start Claude Code with your Claude account, to read and change files in folders you choose. Not checked by watane.` |
| claude-code-shell | `claude-code-shell` | `Can start Claude Code with your stored Claude login and let it run programs in the workspace folders, inside Claude's sandbox. Shell reads stay in those folders, needed system files and Claude's own folders in ~/.claude. Programs and WebFetch reach only domains you allow, and WebFetch also asks claude.ai whether a domain is safe; those domains may lead to local network addresses. WebSearch runs on Anthropic's servers. Not checked by watane.` |

- `GrantKind` has `HttpAny`, serialized as `http_any`; `GrantLine.key` is `http-any`. The install consent and manager details use the same stronger sentence above, including the gateway advice. Both `Http` and `HttpAny` rows appear when a mod asks for both. The existing grant controls give and withdraw `HttpAny`.
- `GrantKind` has `Env`; `GrantLine.key` is `env <prefix>`. A new Env consent line starts unchecked. The app calls `Host::env_names(prefix: &str) -> Vec<String>` for the sorted filtered names when install consent opens and manager details render, showing names but no values. `{other mods}` names each installed mod with a granted overlapping prefix by installed name; two prefixes overlap when either is a prefix of the other. Omit the clause when there is no other mod. `Host::env_names` uses the same source and exclusions as host 6.15.
- For `watane:workflow/workflow` a Call line names the `provider` of its `Call` grant (host 6.4), never the interface's package `watane`; the plan and the consent show it.
- a Call line carries `request_scope: Option<String>` from the proposed pinned caller release or local checked package (unversioned key), and `approved_request_scope: Option<String>` from the installed release/package when that Call was approved. For a manager re-grant of a withheld Call, the give-back line shows the installed release's scope as its proposed text. Neither comes from request input. A scope-only difference makes `new: true` and appears in `offerGrants` through host `new_grants`; `needs_confirmation` asks. A new Call line starts unchecked if its installed grant was withdrawn, even when the scope changed. A queued manager re-grant is refused if the Call or scope differs when the participant answers. Render it in a separate labelled `dir="ltr"` block with `unicode-bidi: isolate`, escaped as text, no markup, active links, or clipping. Show C0/C1 controls and bidi formatting characters as visible Unicode code point escapes, including LF and TAB; escape literal backslashes too, distinguishing them from code point escapes in that display. State that the provider may choose whether to honour it. Manager details show exact approved and proposed text with those display escapes; the Call checkbox controls both. `pkg::same_consent` decides whether an old approval carries through plan, commit, app confirmation and configuration import. Apply `Withheld` before any carry-over. A changed scope and withheld Call remain ungranted.
- `GrantKind` has `PickedFolder` (`picked-folder`); the plan and manager show the same sentence. `GrantLine.key` is `picked-folder`. `GrantLine.picked_folder: Option<String>` (serde default null, native app only) is the resolved path returned by `InstalledMod`, including when the grant is withdrawn but kept. The app never submits a path. No path is shown for an identity without a root.
- `GrantKind` has `FollowedRead` (`followed-read`); `GrantLine.key` is `followed-read`. A newly imported consent line begins unchecked. Manager details use the same words and permit withdrawal. App supplies only current eligible rows through `Dist::followed_explicit()`.
- `GrantKind` has `FollowedKeys` with `#[serde(rename = "followed-keys")]`, equal to pkg text. `GrantLine.key` is `followed-keys`. The grant's short form uses the same complete sentence.
- `{host}` is the host name as `mod.toml` writes it.
- `{interface}` is the interface as `pkg` writes it, for example
  `mods:reading-list/books@0.1.0`.
- `{provider}` is `<slug> (local)` for a local provider and
  `<slug> by <party>` for a published one (pkg names a provider by slug and
  publisher, PKG-F-7).
- `<party>` is `you` for the own key; otherwise `<profile name> (<fingerprint>)` when the parties cache
  knows a name, else `<fingerprint>`. The fingerprint is
  `PublicKey::fingerprint` (log, through dist).
- When a bind of the mod names the grant's provider (host 4.5),
  `{provider}` is the bound mod, followed by ` (in place of <the pinned
  provider>)`; the same holds for the `uses` lines. So the words name the
  mod that the call reaches.
- `GrantLine.key` is pkg's stable text form of the grant (PKG-F-19), for
  example `call mods:reading-list/books@0.1.0 from local/reading-list`.

- **Short form** (W37, the details of 5.3 only). `GrantLine.short` is the
  same sentence in plain words: `{interface}` is the interface's name
  without namespace, package and version (`books` for
  `mods:reading-list/books@0.1.0`), and `{provider}` is the provider's
  installed mod name (else its slug) followed by ` by <party name>` (the
  profile name, else the fingerprint; `you` for the own key) or
  ` (local)`. A bound provider keeps ` (in place of <name>)`. Storage,
  network and manage lines are the same in both forms. A subscription to
  an interface named `events` reads `Receive the events of {provider}`
  (not `the events events`). Example:
  `Call books of Reading list by Alice`. Install and grant consent keep `text` visible for every grant
  because the participant decides on the exact words (APP-F-77). A Call
  line may also show the short wording beside it, retaining the full
  provider and binding labels. If a Call short form repeats anywhere in
  the same view, those lines show the exact wording alone. `GrantLine.short` is
  `#[serde(default)]`; an empty `short` renders `text`.

```rust
pub fn grant_line(grant: &Grant, parties: &Parties, granted: bool, new: bool) -> GrantLine;
// W37: grant_line leaves `short` empty; Core sets it with grant_short for ModView.grants and
// ModView.offerGrants. names: installed mod names by provider identity (<publisher>/<slug> or local/<slug>),
// so a bind can name two providers of the same slug from different publishers.
pub fn grant_short(grant: &Grant, parties: &Parties, names: &BTreeMap<String, String>) -> String;
// grant_line_bound(grant, binds: &[Bind], parties, granted, new); grant_line is it with no binds
pub fn party(publisher: &str, parties: &Parties) -> Party;
```

## 5.2 Consent window

Realises: F-APP-4, APP-F-14, APP-F-16, APP-F-18

Opened by the broker listener for the head request:

```rust
WebviewWindowBuilder::new(app, "consent", WebviewUrl::App("consent.html".into()))
    .title("watane — confirm")
    .inner_size(560.0, 640.0).resizable(false).minimizable(false)
    .always_on_top(true).visible_on_all_workspaces(true)
    .focused(true).center()
```

Then `set_focus()` and
`request_user_attention(Some(UserAttentionType::Critical))`. On
`WindowEvent::Destroyed` of `consent` while its request is open, the app
answers `Deny` (APP-F-18).

**The consent view's reserved look** (F-LOOK-4). `consent.html` carries
the class `consent-view` on its `<html>` element; no other page and no
script of `ui/` uses that class, and `drift.css` (which every mod
copies) has neither it nor a `double` border. Its rules in `style.css` are
under `html.consent-view` only, and no other rule draws a double ring. The
view is solid: `--surface` ground, no glass (no `backdrop-filter`, no
translucent `color-mix`), no aurora (`body::before` is `display: none`).
An ink double ring (`5px double var(--ink)`, radius `--r`) surrounds the
view, and the consent mark is set in Space Mono bold. Drift does not
offer this look (F-LOOK-4), and the sheet that draws it is not served to
mods; a mod can still draw it by hand (its CSP allows its own styles),
so the look is a cue, not a proof: the consent mark is the proof
(F-APP-4, 6.4). The mark's words, the buttons and their behaviour are
unchanged.

## 6. Consent

Realises: F-APP-4, F-INST-1, F-INST-2, F-INST-13, F-INST-16, APP-F-12, APP-F-13, APP-F-15, APP-F-16, APP-F-17, APP-F-18, APP-F-19, APP-F-33, APP-F-53, APP-F-88

### 6.1 Broker

```rust
pub struct Broker { /* Mutex<VecDeque<(AskId, Request, oneshot::Sender<Outcome>)>>, listener */ }
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AskId(String);             // 32 lowercase hex characters from 16 random bytes
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum Answer { Approve { withheld: Vec<Withheld> }, Pick { choice: String }, Deny }
// Internal: preserves why a request ended without a person's answer.
pub(crate) enum Outcome { Answered(Answer), Unanswered(Unanswered) }
pub(crate) enum Unanswered { Destroyed, NotShown, Quit, Timeout }
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Withheld { pub local: String, pub key: String }  // PlanMod.local; GrantLine.key
#[derive(Debug, thiserror::Error)]
pub enum ConsentError {
    #[error("this request is no longer open")] Stale,
    #[error("a withheld grant is not in the request: {0}")] UnknownGrant(String),
    #[error("this answer does not fit the request")] WrongAnswer,
    #[error("the choice is not in the request: {0}")] UnknownChoice(String),
}

impl Broker {
    pub fn new() -> Arc<Broker>;
    /// Queues the request and waits for the answer. Dropping the future removes the request.
    pub async fn ask(&self, request: Request) -> Answer;
    /// Internal variant that preserves an unanswered cause.
    pub(crate) async fn ask_outcome(&self, request: Request) -> Outcome;
    /// The same for a blocking caller (dist). Never on the main thread or a tokio worker.
    pub fn ask_blocking(&self, request: Request) -> Answer;
    /// Internal blocking variant that preserves an unanswered cause.
    pub(crate) fn ask_blocking_outcome(&self, request: Request) -> Outcome;
    pub fn current(&self) -> Option<(AskId, Request)>;
    /// Only commands::consent_answer and a person-requested close call this.
    pub fn answer(&self, id: &AskId, answer: Answer) -> Result<(), ConsentError>;
    /// A view destroyed without a person-requested close calls `end(id, Destroyed)`.
    pub(crate) fn end(&self, id: &AskId, cause: Unanswered) -> Result<(), ConsentError>;
    /// End every open request with the same unanswered cause.
    pub(crate) fn end_all(&self, cause: Unanswered);
    pub fn deny_all(&self);
    /// Called with the new head after each change. One listener.
    pub fn set_listener(&self, f: Box<dyn Fn(Option<AskId>) + Send + Sync>);
}
```

Rules: first in, first out (APP-F-17). `answer` accepts only the id of the
head. `withheld` must be empty for a `Sign` request, and each entry must
name a grant line of that request, else `UnknownGrant`. A `Pick`
request takes only `Pick` or `Deny`, and `choice` must equal the `choice`
of one of its candidates (`UnknownChoice`); an `Install` or `Sign` request
takes only `Approve` or `Deny` (`WrongAnswer`). A `Join` or
`Reach` request takes only `Approve` with no `withheld`, or `Deny`
(`WrongAnswer`). `deny_all` answers
`Deny` to every open request. A view destroyed without a person's close ends
with `Outcome::Unanswered(Unanswered::Destroyed)` through `end`; a person's
close is `Outcome::Answered(Answer::Deny)` through `answer`. Public `ask`
converts an unanswered outcome to `Deny`, as `ask_blocking` does; their
`*_outcome` variants preserve the cause. `deny_all` calls `end_all(Quit)`;
failure to show a view calls `end_all(NotShown)`. A request with no answer
600 s after it was queued ends with `Unanswered(Timeout)`, converts to
`Deny` for public callers and is removed (W19; host refuses at the same
time, host 12.1).

### 6.2 Request (the consent view model)

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Request {
    Install { mods: Vec<PlanMod>, following: Vec<String>, by_program: bool, import: Option<ImportView> }, // install order; Requester::LocalApi; `import` only for 9.4.1
    ConfigSave { identity: String, created_ms: u64, entries: Vec<PlanMod>, id: String, digest: String }, // consent window only
    Sign { statement: Statement, signer: Party, details: Vec<Detail> },
    ModSign { asker: String, name: String, origin: String, origin_client: Option<String>, purpose: String, length: u32, digest: String }, // P17 (6.3.1); asker, name and origin from host transport and catalog
    /// 9.7: the named provider of `consumer` is not available; pick one that fits.
    Pick { consumer: String, provider: String, cause: String, candidates: Vec<Candidate> },
    /// 9.8: a machine presented a pairing code; the anchor asks.
    Join { node: String, role: Role, text: String },           // node: short key; text: node::words::join_asked
    /// 9.8: a choice that lets someone else's endpoint in (W32).
    Reach { what: Reach, url: Option<String>, text: String },  // text: node::words::relay_add or dht_on
}
/// 9.4.1: what an imported file says beside the plan. Every string is untrusted file content or a cause (textContent only).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImportView {
    pub signer: String,                  // party label of the identity the file names
    pub created_ms: u64,                 // shown as the creation time; never "older"
    pub verified: bool,                  // dist verified the signature for this home's identity
    pub notice: Option<String>,          // the named error of an unverified file (malformed, bad signature, foreign identity)
    pub missing: Vec<MissingPin>,        // disabled differences: pins that could not be fetched, with the cause
    pub absent: Vec<String>,             // installed mods the file does not name (they stay)
    pub differences: Vec<String>,        // every difference in words, `missing` and `absent` included
    pub withheld: Vec<Withheld>,         // the file's own withheld grants, unchecked at load; empty unless `verified`
}
pub struct MissingPin { pub release: String, pub cause: String }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role { Full, Light }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach { Relay, Dht }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub choice: String,               // ReleaseRef text; the answer names it
    pub name: String, pub summary: String, pub version: String,
    pub publisher: Party,             // verified (status ok); a compromised channel is never a candidate
    pub origin: Option<String>,       // ReleaseRef text of its origin, the publisher's claim (W24)
    pub installed: bool,              // already installed in this home
    pub checked_at: Option<u64>,      // ms since the Unix epoch; the hit's mark (5.10 of dist)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanMod {
    pub local: String, pub name: String, pub slug: String, pub version: String,
    pub release: Option<String>,      // ReleaseRef text; None = local
    pub publisher: Option<Party>,     // None = local; Some = signature verified by host
    pub becomes_main: bool,           // default false; selected proposal when no main is set (5.4)
    pub replaces: Option<String>,     // the installed version that this replaces
    pub grants: Vec<GrantLine>,
    pub uses: Vec<String>,            // providers, as {provider} of section 4
    pub object_methods_without_gone: Vec<String>, // checked methods on given or received objects that cannot report gone (pkg 4.7)
    pub origin: Option<String>,       // origin reference with installed name/party when known, the publisher's claim
    pub binds: Vec<String>,           // one line per new bind
    pub edges: Vec<String>,           // every provider edge, including unchanged providers; words.rs: "<consumer> needs <interface> from <provider>", words.rs: "<to> in place of <provider> (your pick)"
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Party { pub name: Option<String>, pub fingerprint: String, #[serde(default)] pub you: bool }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrantLine { pub key: String, pub kind: GrantKind, pub text: String, pub granted: bool, pub new: bool,
                       #[serde(default)] pub held: bool, // installed grant, read-only at its current state
                       #[serde(default)] pub optional: bool,
                       #[serde(default)] pub affected: Vec<String>, // dependent local names if withheld
                       #[serde(default)] pub picked_folder: Option<String>, // P16: native view only; no manager WIT path
                       #[serde(default)] pub short: String,    // W37: section 4, short form
                       #[serde(default)] pub request_scope: Option<String>, // P22: only on Call; proposed text
                       #[serde(default)] pub approved_request_scope: Option<String>, // P22: installed approved text, if any
                       #[serde(default)] pub env_names: Vec<String>, // P22: only on Env; filtered, no values
                       #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub kept: bool } // 6.3
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantKind { Storage, Http, Call, Subscribe, Env, HttpAny } // HttpAny serializes as http_any
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Statement { Profile, Release, Withdraw, List, Include, Unlist }   // the last three: index statements
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Detail { pub label: String, pub value: String }
```

The install `digest` is lowercase hex of host `Plan::digest()` (host 2.4).
`HostConfirm` copies every edge and optional mark from `PlanEntry`; it
computes no authority from app words. For each grant, `GrantLine.key`
remains pkg 5.1 Display; `optional` is true only when the corresponding
pkg 4.2 mark key is in the release-verified `PlanEntry.optional_grants`. The answer sends the same digest
and withheld keys to host 12.1. A required withheld grant shows `affected`
including its holder; an optional grant shows no warning.

`GrantLine.granted` is used in `ModView`; in an install request a grant already held by an installed mod is shown read-only with its current granted or withdrawn state. Only grants newly requested by the plan are choices. The read-only line carries `held: true`; withheld answers cannot name it. The same view omits binds already held, while edges still name the selected provider.
`HostConfirm` sets `PlanMod.becomes_main` for only the first proposing entry
when no main mod is set. The host's `PlanEntry` omits `main`, so the app
reads `Mod::main()` from the documented `staging/<random>/mod/` layout
(host 4.2), matching the repacked package id to the entry rather than just
its slug or version. This covers folder and published plans without adding
a sibling interface. Missing `becomes_main` in old fixtures
means false.
`consent_get` returns `{"id": AskId, "mark": "<w1> <w2>", "request": Request}`:

```json
{"id":"9f0c…","mark":"cedar otter","request":{"kind":"install","by_program":false,"mods":[
 {"local":"reading-list","name":"Reading list","slug":"reading-list","version":"0.1.0","release":null,
  "publisher":null,"becomes_main":false,"replaces":null,
  "grants":[{"key":"storage","kind":"storage","text":"Keep its own data on this device","granted":true,"new":true}],
  "uses":[],"origin":null,"binds":[]}]}}
```

Sign details, in this order. Readable names precede the full key or
ReleaseRef after ` — `; the full value remains visible:

| Statement | Details (label: value) |
|---|---|
| `release` | `Release`: `<slug> <version> — <ReleaseRef>`; `Package`: package id (64 hex); `Size`: bytes; `Source included`: `yes` or `no`; `Summary`; `Made from`: `<slug> <version> by <party label> — <ReleaseRef>`, or `none` |
| `withdraw` | `Release`: `<slug> <version> — <ReleaseRef>` of the withdrawn release; `Reason` |
| `profile` | `Name` |
| `list` | `Mod`: `<slug> by <party label> — <key>/<slug>`; `Location`: the link's base; `Note` (or `none`) |
| `include` | `Index`: `<party label> — <key>`; `Location`; `Note` (or `none`) |
| `unlist` | `Ends`: `list` or `include`, and its `Mod` or `Index` value as above |

HostConfirm uses every active `PlanEntry.binds` for grant and `uses` words.
For `PlanMod.binds`, it omits binds already held by the installed mod with
that local name, so this list shows only new picks. Missing `origin` and `binds` in driver
fixtures mean `None` and an empty list.

`you` defaults to false when deserializing old fixtures. Every party label renders
`you: true` as `you`; otherwise it renders the profile name and fingerprint,
or the fingerprint when no profile is stored. `signer` is the own identity.
App reads of an installed mod's `mod.toml` (main selection, judge eligibility and library details) use `Host::read_installed_mod(&LocalName)`; the host resolves the active catalog generation. Tests inspecting installed package files resolve the current generation first.

### 6.3 The consent page

P16 folder: a newly imported `picked-folder` line (fresh install or update adding the import) begins unchecked. Its single label is the section 4 grant sentence; without a kept root the hint says `Watane will make a new empty folder for this mod.` When `PlanEntry.kept_folder` is true, the hint instead says `Your folder and its files were kept from before. Allowing this mod brings them back.` and the line carries the existing `data kept from before` label. Checking it includes this grant in the approval; no chooser or path input exists. The existing 800 ms focus gate still applies, with no new checkbox timer. The app shows the resolved path only after commit, in native mod details and its manager view; `manage.mods()` omits it. An unchecked new line withholds only this grant; Deny refuses the whole install and makes no root. A held grant and binding follow confirmed and automatic updates without a new line; dropping the import keeps the root bound but unreachable. A later re-import needs approval and reattaches the identity-checked root. `POST /api/install` opens the same native consent as other API installs; a CLI or app-less home with no native consent cannot grant a new folder. Native mod details give back a withdrawn declared grant through its existing switch, with no additional confirmation view. A manager cannot request it.


`ui/consent.js`:

- On load: `consent_get`. Render the request. Set every untrusted string
  with `textContent`, never with `innerHTML`.
- Header: the mark, and the title `Install <name>` for one new mod, `Update <name> to <version>`
  for one mod with `replaces`, or `Install <n> mods` for multiple mods; `Sign a release`,
  `Sign a withdrawal`, `Sign your profile`, `List in your index`,
  `Include in your index` or `End a listing`; for `by_program` also
  `Asked by a program on this device`.
- An install shows one block per mod: name, version, then
  `<slug> <version> by <party label> · signature verified — <ReleaseRef>`,
  with the readable part first and the full reference last, or `local`; `replaces <version>`
  if set; when `becomes_main` is true, a separate paragraph reads exactly
  `<name> opens when watane starts, in place of the manager.` It is absent
  for every other mod, including proposals when a main mod is already set.
  When any `object_methods_without_gone` list is nonempty, explain once above
  the mod blocks that a call after the maker disappears ends the holder's instance;
  a later call restarts it. Show each affected mod's checked method names in
  its own block. Render the names with `textContent`. This warning
  applies to folder and published install plans and is absent for an empty list.
  Then each grant line with a checkbox `Allow`, checked at load; a new grant carries
  the label `new`. The `Storage` line of an entry whose `kept_state`
  is true (host 4.2 step 6, a reinstall after `Keep data`) has `new` false
  and `kept` true, and carries the label `data kept from before` in place of
  `new`; every other line of that entry is as before. P16: a `PickedFolder` line with `PlanEntry.kept_folder` uses the same `data kept from before` label and the kept-folder hint of 6.3, even if `kept_state` is false. Then `uses <provider>` lines; step 5: `made from
  <origin> (the publisher says so)` when set, and each `binds` line.
- A pick has the title `Choose a mod for <consumer>`, the text
  `<provider> is not available: <cause>`, and one radio button per
  candidate: name, version, summary, `by <party> · signature verified`,
  `made from <origin>` when set, `installed` when set, and the check age.
  None is selected at load. The approve button reads `Use this mod`; it
  is also disabled while no candidate is selected. A click sends
  `consent_answer({id, approve: true, withheld: [], choice})`.
- A Sign request whose current `Status.identity.signed` is false and whose
  home holds an identity adds the standalone line `After this, this home
  cannot join your other machines.` This is read at the signing callback,
  including publish; a signed home or a replica has no such line. The
  adapter sends it as a detail with an empty label, rendered as its value
  alone through `textContent`.
- Buttons: `Deny` and `Approve`. Deny has an accessible label and tooltip
  that include the heading of the request it declines. Requests with
  `asked_by` offer `Deny and stop asks from <asker name>` after `Deny`
  (17.4). `Deny` has the focus at load. The page has
  no form and no default button; Enter and Space act only on the focused
  control.
- `Approve` is `disabled` at load, on each window `blur`, and for 800 ms
  after each window `focus` (APP-F-16).
- A click sends `consent_answer({id, approve, withheld, choice, stop})`; `stop` is optional
  and false by default (17.4); `withheld` lists
  each unchecked grant as `{local, key}`; `choice` is null except for a pick.
  `consent_answer` maps the arguments to `Answer`:

  | Request | `approve` | `choice` | Answer |
  |---|---|---|---|
  | any (without `stop`) | false | any | `Deny` |
  | `install`, `sign` | true | null | `Approve { withheld }` |
  | `mod_sign` | true | null, no withheld grants | `Approve { withheld: [] }` |
  | `install`, `sign` | true | a text | `WrongAnswer` |
  | `mod_sign` | true | a text or withheld grants | `WrongAnswer` |
  | `pick` | true | a text | `Pick { choice }` (then `UnknownChoice` if no candidate has it) |
  | `pick` | true | null, or `withheld` not empty | `WrongAnswer` |

  With `stop: true`, a request with `asked_by` maps to `Deny` regardless
  of the other answer arguments; one without gives `WrongAnswer`. A `mod_sign` request has no `asked_by`, so `stop` on it is `WrongAnswer` and the page hides the stop button. After
  answering, withdraw `manage` through the same path as `grant_withdraw`,
  including its page reload. `manage` and `read` accept approval only with
  no withheld grants and no choice.

  The driver's `ask` returns the `Answer` JSON as before, with the new
  variant `{"answer":"pick","choice":"..."}`. No `Answer` is persisted. The Rust side answers the broker
  and closes the window; the listener opens the next one.

### 6.3.1 Mod signature request (P17)

For `IdentitySign`, dist creates `SignRequest::ModSign` (dist 3); the app maps it to its own `Request::ModSign` through the existing Broker, separately on every `sign` call. The view is built in `ui/consent.js` from the request, every text through `textContent`. The title is `Sign bytes for <name>?`, `<name>` the installed local name (host 6.12). Exact body: `Asked by <name> (<origin>)` (`origin` is the publisher key or `local`), `Asker identity: <asker>` (`<publisher>/<slug>` or `local/<slug>`), `From agent tool <origin client>` only when an agent tool started the call, `Purpose: <purpose>`, `Bytes: <length>`, `BLAKE3: <lowercase hex digest>`, and `Anyone given this signature can show that you signed these bytes, even after you remove the grant.` The digest is computed by dist from the exact payload. The asker, name and origin come from host transport and catalog, never mod arguments. Deny is focused by default; Approve is disabled at load, on blur, and until the 800 ms focus gate of 6.3 passes. The 6.4 consent mark applies. W19 timeout and closing answer Deny. Only `Approve` with no withheld grants or choice, or `Deny`, is valid. No manager, page, agent, CLI or HTTP route answers. Requests queue individually. Dist calls the host-provided live-grant callback before the prompt and after yes, before signing; withdrawal during a prompt prevents signing, while the open prompt may remain until answered or timed out. The host 6.3 consent wait excludes that wait from the active call deadline. On a keyless home it returns `no-identity`; after restore with an unconfirmed own head it returns `own-head-unconfirmed`; a compromised own channel returns `compromised`. No real identity is available in preview. The public-key read requires the grant but no per-read prompt. `Status.identity.signed` includes the durable `mod-signed` marker (P17 or configuration); the join flow, the first-publish warning and restore checks treat it like an own head.

> For a mod on `watane:host@0.1.0` the code signs on the host's calling thread. Under `watane:host@0.2.0`, `identity-sign.sign` is an `async` import (`spec/design/S434.md` 1.3): the guest's task waits for the person, and the instance serves other calls meanwhile. No guard holds the wait and no 10 s limit applies to it. The 600 s bound of this section stays.

A `ConfigSave` request uses the same Broker queue, consent window, 6.4
mark, focused Deny, 800 ms focus gate, 600 s timeout and main-window-only
answer as `Sign`. The order is dist's: `configuration_save` builds the body and
calls `Dist::sign_configuration`; dist encodes it once, computes the digest and asks
`Confirm::confirm(SignRequest::ConfigSave)` once under its own mutex (9.2); only yes
lets dist sign. The app signs nothing and passes no body. Dist's request carries only
the entry count, so `configuration_save` leaves the entries to show (`PlanMod`s of the
installed mods: every grant allowed or withheld, every connection) in a one-shot slot that
`DistConfirm` takes; a request with no save in progress, or whose identity, id, time or
count differs from it, is refused without asking. The view shows the identity, the id, the creation time
(UTC), the lowercase BLAKE3 body digest supplied by dist, every entry and its bindings; the app never invents or
changes that digest. `Approve` takes no withheld grants (`WrongAnswer`). A manager, agent, local API or page cannot open or
answer this save prompt.

### 6.4 The consent mark

Two words that a mod cannot know. `mark::read_or_create(home)` reads
`<home>/app/mark`. If the file is missing, or is not two words of `WORDS`
separated by one space and followed by `\n`, it draws 2 random bytes `b0`,
`b1` and writes `WORDS[b0 % 64] + " " + WORDS[b1 % 64] + "\n"` (mode 0600).

```rust
pub const WORDS: [&str; 64] = ["amber","anchor","apple","arrow","aspen","badge","basil","beacon",
 "birch","bison","bloom","cabin","cactus","canyon","cedar","cliff","clover","comet","coral","crane",
 "delta","dune","eagle","ember","fern","fjord","flint","forest","garnet","glacier","harbor","hazel",
 "heron","island","ivory","jade","juniper","kayak","lagoon","lantern","lemon","lily","maple","meadow",
 "mesa","moss","nectar","oak","olive","orchid","otter","pebble","pine","prairie","quartz","raven",
 "reef","river","saffron","sage","spruce","tulip","walnut","willow"];
pub fn read_or_create(home: &Path) -> std::io::Result<String>;   // "cedar otter"
```

The mark reaches a page only through `status` and `consent_get`, which only
`main` and `consent` can call. It is in no served file.

## 17. A mod as manager

Realises: F-APP-9, APP-F-70, APP-F-71, APP-F-72, APP-F-73, APP-F-74, APP-F-75

It follows W35 and host 6.10. The app's own manager (5.3, 5.4)
stays as it is: a native view on the same host functions. This section
adds what a managing mod needs from the app: the words of the grant, the
consent requests a manager starts, and the windows its reductions close.
It needs no new Tauri command and no local API route: a manager reaches
the app only through the host's `Confirm` (host 12.1).

### 17.1 Requirements

The requirements are APP-F-70 to APP-F-75 in `FUNCTIONAL.md`, A mod as
manager.

### 17.2 Words

A new row of section 4:

| Grant | `kind` | `text` |
|---|---|---|
| manage | `manage` | `Manage your mods: see every mod and its grants, turn mods off, withdraw grants, and ask you to add, turn on or remove mods` |

`GrantKind` gains `Manage`; `GrantLine.key` is `manage` (pkg 5.1). The
details switch of 5.3 withdraws and gives it back like any grant, with the
existing `grant_withdraw` and `grant_give`.

The asker of a request is `<name> (local)` for a local manager and
`<name> by <party>` for a published one (section 4).

### 17.3 HostConfirm::manage

`HostConfirm` (9.2) implements `Confirm::manage` and `Confirm::reduced`.
`manage` runs each `Ask` as the app's own button does, with the manager
named, and maps the result: the change made gives `Approved`; a `Deny`
of the participant, or the host's `refused` after one, gives `Denied`;
any other error gives `Failed(<its text>)`.

Host polls this future on its own small runtime. `manage` posts its async
work to the app runtime and awaits the join handle; dist work remains in
the existing blocking tasks on that runtime. Dropping the host future
aborts the app task, so a pending manage consent cannot later act. No
second app runtime is created.

| `Ask` | The app |
|---|---|
| `Install { release, link }` | If `link` is set and names a channel that dist does not already read (own, followed, or a chosen index), first `Request::Read` (17.4), with no network request before the answer (host Q30, answered b). A deny ends the request `Denied` and reads nothing. On approve, the app reads the link with `node.read_link`, retaining its verified `Fetched` and link for planning and `follow_fetched`. Unlike `open_link`, this does not follow before the install. The existing dist checks for listed locations still apply. Then, for every request, the path of `install_release` (7), with a pick request (9.7) when a provider is missing, and `host.install(plan, Requester::Mod(by))`, whose consent shows as for any manager install. After an install from a link that was read this way, the channel is followed as `install_link` follows it (`follow_fetched`); a read that leads to no changed release follows nothing. In a mixed plan, only fetched releases whose plan entry is changed can follow a publisher. Without a link, or with a link of a channel already read, dist fetches only through the bases it already holds (dist 5.11). |
| `Update(local)` | The offer of that mod (`ModView.offer`, 9.5); none gives `Failed("no update is offered for <name>")`. Else install it as `Install` does, with `Requester::Mod(by)`. |
| `Enable(local)` | `Request::Manage` with `Enable`; on approve, `host.enable`. |
| `Grant { local, grant }` | `Request::Manage` with `Grant` and the grant line; on approve, `host.grant`. |
| `Remove { local, delete_data }` | `Request::Manage` with `Remove` or `RemoveData` and the users of APP-F-67; on approve, what `mod_remove` does: `views::close_mod`, `host.remove(local, delete_data)`, and the main mod file of 5.4. |

`HostConfirm::install` with `Requester::Mod(by)` builds `Request::Install`
with `asked_by` set (17.4). The host asks it for any plan with a new or
updated entry (host 12.1), so an update with no new grant shows too
(APP-F-72).

`reduced(by, reduction)` must not block: it posts to the main thread and
returns. `OpenPage(local)` (host Q31) opens or focuses `mod-<local>` as the
Library's Open does (`views::open_mod`), unless a consent request is open
(`Broker::current` is some): then it opens nothing and is dropped, not
kept for later. `Disable(local)` and `ClosePage(local)` close `mod-<local>`
(`views::close_mod`); `Disable` also keeps the notice `Turned off by
<asker>` for `local` in memory, which `ModView.notice` shows until the app
restarts or the mod is enabled. `Withdraw` keeps `Grant withdrawn by
<asker>` the same way.

### 17.4 Consent requests

```rust
// Request::Install and Request::Pick gain, with #[serde(default)]:
//     asked_by: Option<Asker>,                      // the manager that asked
// Absent askers are omitted when serialized to preserve earlier request JSON.
pub enum Request {
    // ... the variants of 6.2, and:
    /// 17.3: an enable, a grant or a removal that a manager asks for.
    Manage { asked_by: Asker, action: ManageAction, target: Target,
             grant: Option<GrantLine>, users: Vec<String> },
    /// (host Q30): a manager names a link of a channel this home does not read.
    Read { asked_by: Asker, link: String, release: String },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asker { pub local: String, pub name: String, pub publisher: Option<Party> }   // None = local
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target { pub local: String, pub name: String, pub version: String, pub publisher: Option<Party> }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManageAction { Enable, Grant, Remove, RemoveData }
```

A `Manage` request takes only `Approve` with no `withheld`, or `Deny`
(`WrongAnswer`), as `Join` does (6.1). `grant` is set only for `Grant`;
`users` holds the APP-F-67 names (the enabled mods that call it or
receive its events) only for `Remove` and `RemoveData`.

The consent page (6.3): every request with `asked_by`, including `manage`,
starts with `Asked by <asker>, which manages your mods`. This names the
asker's publisher or local status (APP-F-71); the table lists the remaining
lines for `manage`.

| Request | Title | Lines |
|---|---|---|
| `install` with `asked_by` | as 6.3 | first line `Asked by <asker>, which manages your mods`; the rest as 6.3 |
| `pick` with `asked_by` | as 6.3 | the same first line |
| `manage`, `enable` | `<asker name> asks to turn on <target name>` | the target as an install block names it (name, version, party or `local`) |
| `manage`, `grant` | `<asker name> asks to give <target name> a grant` | the target; the grant line, with no checkbox |
| `manage`, `remove` | `<asker name> asks to remove <target name>` | the target; `Its data is kept. Installing it again brings it back.`; `Used by: <users>` when not empty |
| `manage`, `remove_data` | `<asker name> asks to remove <target name> and delete its data` | the target; `Its data is deleted. This cannot be undone.`; when a folder root is bound or kept, `This also deletes the files in its Watane folder.`; `Used by: <users>` when not empty |
| `read` | `<asker name> asks to read <link>` | the first line; `To install <release>, this home reads the channel of this link. It has not read it before.` |

The `Manage` request carries `folder_files: bool` (default false). For `remove_data`, the app sets it when the installed target has a bound or kept folder root; the consent page uses it for the folder deletion sentence.

A `Read` request takes only `Approve` with no `withheld`, or `Deny`, as
`Manage` does.

**Stop asks** (host Q32). Every request with `asked_by`
(`install`, `pick`, `manage`, `read`) shows a third button, `Deny and stop
asks from <asker name>`, after `Deny`. It is not gated by the 800 ms rule
(it only reduces) and never has the focus at load. A click sends
`consent_answer({id, approve: false, withheld: [], choice: null, stop: true})`:
the app answers `Deny`, then withdraws the asker's `manage` grant with
`host.revoke(<asker local>, Grant::Manage)`, as the details switch does. So
the request reads `denied`, and the manager's next request traps
`not_granted` until the participant gives the grant back. `stop: true` on a
request without `asked_by` is `WrongAnswer`. `stop` is optional and false
by default, so earlier callers are unchanged.

The buttons, the focus rule, the 800 ms gate and the mark are those of
6.3 and 6.4: a manager cannot cover, imitate or answer the consent view
(APP-F-71). Every untrusted string, the asker's name included, is set
with `textContent`.

### 17.5 Tests

Fixtures: **Desk** is host's prebuilt `manager` (host 13.1; `name =
"Desk"`) copied to a temporary folder, with the page of
`tests/fixtures/desk-ui/ui/` and `main = true` added to its `mod.toml`.
The page has one button per `api` function, with text inputs for the
local name and the release, and shows each result or error code as text.
On `watane:grant-changed`, Desk re-reads in the existing document.
An outstanding call retains its original response.
Host applies or drops the call's outbox; withdrawing `manage` cancels any
pending management request and drops the app future and its consent (17.3;
host 6.10). Giving it back cannot revive that request.
**Weather** is a copy of the fixture `reading-list` with `name =
"Weather"` (local name `reading-list`), **Notes** a copy of the fixture
`recommendations` with `name = "Notes"` (local name `recommendations`;
it holds state and calls Weather), and **Book club** a copy of host's
`counter`, published from Ivy's home made with `watane_dist` and listed in
Ivy's index, as `tests/it/find.rs` does.

| Test | Checks | Oracle |
|---|---|---|
| `folder_line_new_unchecked`, `folder_update_keeps_binding`, `folder_detail_path_and_keep_words`, `folder_give_reattaches` | new import unchecked; confirmed and automatic updates keep grant and path; detail shows kept path and delete-data words; give-back reattaches (F-RUN-13, F-INST-5, F-INST-11) | literal UI text and `InstalledMod` path |
| `followed_read_words` (`tests/it/followed_read.rs`) | new line unchecked and withheld on approve | submitted decision; F-RUN-14 |
| `scope_escaped_in_consent_and_manager` (`tests/it/scope.rs`) | new Env line unchecked, matching names and no values; isolated literal scope text appears on install and manager consent | consent and manager DOM; F-VAULT-4/5 |
| `consent::tests` | `Manage` and `Read` take `Approve` with no withheld, or `Deny`; else `WrongAnswer`; `stop` denies only requests with `asked_by`, with legacy answers unchanged | the answers that the test submitted |
| `words::tests` | the `manage` row of 17.2; the asker label for a local and a published manager | literal strings |
| `tests/it/gui_shell.rs` | through the driver's `ask`: an `install` with `asked_by`, a `manage` request of each action, and `read` show the title and lines of 17.4; hostile links and asker names show as text; requests with `asked_by` show the stop button and keep Deny focused | `eval` of the consent DOM text |
| `tests/it/manage.rs` | APP-S-43 to APP-S-48 | below |
| `tests/it/j10.rs` | J10 on the real app: the steps of spec/FUNCTIONAL.md J10 with the fixtures above | the window labels the driver reports; the consent DOM text; `<home>/generations/<active-id>/mods/` and `<home>/app/main` read with `std::fs`; Desk's page DOM text |

Scenarios of `tests/it/manage.rs`:

- **Grant notification**. Hold the response of a real Desk request
  while withdrawing its `manage` grant. The same page receives the
  notification, the held response can settle, and its next call settles
  with a result or `not_granted`. Withdrawal closes the pending consent;
  after give-back the old request reads `denied` and a new request can be
  decided. Notes remains installed throughout the cancellation.

- **APP-S-43 Grant words** (APP-F-70). The plan of Desk shows the line
  `Manage your mods: ...` of 17.2 with `new`; its details after install
  show it with a switch.
- **APP-S-44 Turn off** (APP-F-74). With `mod-reading-list` open, Desk's page calls
  `api.disable` with `reading-list`: the window `mod-reading-list` closes and
  Weather's details show `Turned off by Desk (local)`. After a restart the
  notice is gone and Weather is still off.
- **APP-S-45 Install asked** (APP-F-71, 72, 75). Desk asks to install Book
  club's release with Ivy's link: the consent view's first line is `Asked
  by Desk (local), which manages your mods`; a deny leaves `<home>/generations/<active-id>/mods/`
  unchanged and Desk's page shows `denied`; a second ask and an approve
  install it, and Desk's page shows `approved`. A link to a channel this
  home does not read first asks to read it (APP-S-73 Read asked).
- **APP-S-46 Update asked** (APP-F-72). With an update of Book club offered that
  adds no grant, Desk's `request-update` shows the consent view with the
  `Update ... to ...` title and the asked-by line.
- **APP-S-47 Remove with data** (APP-F-73). Desk asks to remove Notes with its
  data: the title is `Desk asks to remove Notes and delete its data`, with
  no `Used by` line, because no mod uses Notes; after approve, `<home>/generations/<active-id>/mods/recommendations/` is gone and its state does not
  come back on a reinstall. Desk asks to remove Weather, which Notes uses:
  the `Used by: Notes` line shows; a deny keeps Weather.
- **APP-S-73 Read asked** (host Q30). Desk asks to install a release with the
  link of a channel this home does not read, served by a loopback
  listener: the first consent reads `Desk asks to read <link>`; a deny
  ends `denied` and the listener gets no connection; a second ask, approved
  twice (read, then the install's own consent with the asked-by line),
  installs it, and the channel is then followed.
- **APP-S-74 Stop asks** (host Q32). Desk asks to enable Weather; `Deny and stop
  asks from Desk` ends it `denied`, Desk's `manage` grant reads withdrawn
  in its details, and Desk's next request shows `not_granted`. Withdrawal
  notifies Desk as the details switch does; after give-back, querying
  the original request shows `denied`, and a new request can be approved.
- **APP-S-75 Open page** (host Q31). Desk's `api.open-page` with `reading-list`
  opens the window `mod-reading-list`; with a consent request open it opens
  no window; for a mod with no page it shows `bad_request`.
- **APP-S-48 Enable and grant** (APP-F-71). With Weather off, Desk's
  `request-enable` shows `Desk asks to turn on Weather`; approve enables it.
  With Notes's call grant withdrawn, `request-grant` shows the grant line;
  approve gives it back.

### 17.7 Security properties

| Property | Enforced by | Test |
|---|---|---|
| A manager adds nothing without the participant | every `Ask` goes through the broker; a changed install with `Requester::Mod` asks (host 12.1); a `Manage` or `Read` request takes only `Approve` or `Deny` | APP-S-45 to APP-S-48, `consent::tests` |
| The participant sees who asks | `asked_by` and `Manage.asked_by`, from the host's `by`, never from the manager's arguments | APP-S-45, `gui_shell` |
| A manager's install reads no new host without the participant | a `link` of a channel dist does not read waits for an approved `Read` request (17.4); otherwise dist fetches through known bases only | APP-S-45, APP-S-73 Read asked |
| A manager cannot open a window over a consent | `OpenPage` opens nothing while `Broker::current` is some | APP-S-75 Open page |
| A manager has no app command | it has no window of its own beyond `mod-<local>`; section 14 holds for it as for any mod | APP-S-6 |

## Not designed yet

- F-INST-17: the consent view's warning of an object, handed out or received
  by a mod of the plan, whose calls leave no room for a "gone" answer.
