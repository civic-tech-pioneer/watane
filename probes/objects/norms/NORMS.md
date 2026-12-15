# Objects across mod links: API norms (checklist)

Status: pilot for assumption O8 (`spec/design/objects/PROBES.md`), 2026-12-13. A checklist for
a mod's public API (its `wit/`) and the code behind it, once objects (WASI resources and
resources a mod defines) can pass between mods. Written for an evaluating agent and for a person
reviewing a mod; `FINDINGS.md` says how it went on three mods.

Words used here:

- **Grant-bound object:** an object whose methods use a grant of its maker (an `[http]` host, the
  any-HTTPS grant, a vault scope, a Claude account, the maker's state) or act under a caller's
  approved request scope or consent.
- **Holder:** the mod that has the object now. **Maker:** the mod whose store runs its methods.
- **Crossing:** an object in a parameter or result of an exported or imported function, in a
  record or variant, in a list, or in a stream or future.

Each norm: the rule, why, and how to check it. "WIT" means it can be checked from the `wit/`
folder alone; "code" means it needs the code behind the exported interface.

## N1. Own grants stay home

- **Rule:** an object whose methods use the mod's own grants does not cross, unless the
  interface says it is the product (what it can do, for whom) and N2 and N3 hold for it.
- **Why:** a holder gets the maker's authority by possession; the person granted it to the maker
  only.
- **Check:** WIT: list each resource type that crosses (results of exports, parameters of
  imports, record fields, `list<T>`, `stream<T>`, `future<T>`). Code: for each, find the host
  imports its methods call (`http`, `env`, `state`, vault `read`, `claude-*`); any grant use not
  named in the resource's doc is a finding.

## N2. Made for one caller, limited to that caller's scope

- **Rule:** an object made for a caller acts only within the scope that caller was approved
  for when it was made (a key, a host, a profile), never the maker's wider grant.
- **Why:** a gateway or vault holds `*`; an object made for a caller with scope `api.jev.ai`
  must not reach other hosts or keys when passed on.
- **Check:** code: the constructor reads the caller's approved scope (`caller.request-scope`
  or the mod's own allow list) and stores it in the object; each method checks against the
  stored scope, not against the maker's own grant. WIT: the resource doc names the scope.

## N3. Withdrawal stops handed-out objects

- **Rule:** each method of a grant-bound object re-checks, at each call, that the grant or scope
  it was made under still stands, and answers a `revoked` (or `not-in-scope`) case when not.
- **Why:** the person withdraws a grant to stop a mod now, including objects already handed out.
- **Check:** WIT: the methods' `result` error type has a revoked case. Code: the check runs in
  every method (a generation number, the live scope, an allow list), not only in the
  constructor; withdrawal paths (a page's `withdraw`, the host's withdrawal) bump or clear what
  the check reads.

## N4. A revocation path exists and is reachable

- **Rule:** a mod that hands out grant-bound objects offers a way to withdraw them that the
  person can reach (its page, a `withdraw` function, or a shared `Revocable` interface), and
  says how fast it takes effect.
- **Why:** N3 needs something to re-check against; without a path the object lives until the
  holder drops it.
- **Check:** WIT: a `withdraw` or `revoke` function, or the resource implements a `Revocable`
  interface. Code: the function changes what N3 reads; a batched or deferred withdrawal says
  so in its doc (how many, when the rest ends).

## N5. Calls to the maker can answer "gone"

- **Rule:** every method that needs the maker (calls into its store, its grants or its state)
  returns `result<T, E>` where `E` has a case the holder reads as "the maker is stopped or
  removed" (`gone`, `unavailable`), separate from other failures.
- **Why:** the holder then chooses a default or an error; a plain-value method has no way to
  answer when the maker is gone except a trap.
- **Check:** WIT alone: each method of each crossing resource; flag plain-value results and
  error types with only a free-text case (`backend(string)`, `failed(string)`) as partial.

## N6. Owned data is plain data

- **Rule:** what the holder may keep reading after the maker stops (a name, a status, a copy of
  results) is handed over as values (records, lists, strings) next to the object, for example
  `get` returning `record { name: string, handle: key }`; a resource method is never documented
  as "answers without the maker" (revised after the pilot: methods run in the maker's store, so
  only the host could make that true, see O3).
- **Why:** a stopped maker should change an object's behaviour, not destroy data the holder
  already owns.
- **Check:** WIT: plain-value methods documented as working without the maker are findings;
  snapshot records next to the object pass. Code: the record is filled at creation.

## N7. Move, not share

- **Rule:** a grant-bound object crosses as `own<T>` (moved), the maker keeps no second handle
  to it for another holder, and no copyable string id stands in for it unless each use is
  checked against the caller's identity.
- **Why:** with one holder at a time, the person can see and reason about who has it; an id
  string or a clone can be handed to many mods unseen.
- **Check:** WIT: `own<T>` vs `borrow<T>` across exports and imports; `string` ids (`stream-id`,
  `session`) returned to callers. Code: no clone or duplicate method; ids checked against
  `caller.identity()` on each use (the "not-yours" pattern).

## N8. No secret values in objects that cross

- **Rule:** no field, method result, error payload or debug text of an object that crosses holds
  a secret value (a key, token, password, cookie, credential header); an object refers to a
  secret and never contains it. A method may return a secret only to a caller whose own
  approved scope would let it read that secret directly (revised after the pilot: no more than
  the plain read gives); it never writes the secret into something the holder owns or returns
  it on possession alone.
- **Why:** an object outlives the call and can be passed on; a secret inside it goes with it.
- **Check:** WIT: string results and fields named or documented as value, key, token, header,
  credential, and the check the doc names for them; free-text error payloads. Code: what fills those strings; any method that puts a
  secret into a holder-owned request, buffer or stream.

## N9. Consent-bound objects go only to the consented party

- **Rule:** an object made under a person's consent for one mod (a Claude session, a toolset, an
  approved scope) is handed only to that mod, checked by identity, and the interface doc names
  who may receive it.
- **Why:** consent names a mod; passing the object to another mod gives that mod what the person
  did not consent to.
- **Check:** WIT: doc says who may call / receive. Code: the export checks `caller.identity()`
  against a pinned or allowed identity before making or returning the object.

## N10. Fail with a result, not a trap

- **Rule:** methods of crossing objects turn host refusals, missing state and decode failures
  into an error case; no `expect`, `unwrap` or `panic!` on host calls in method bodies.
- **Why:** a trap in the maker's store during a relayed call stops the maker for every holder,
  and the holder sees no case it can handle.
- **Check:** code: `expect(`, `unwrap()`, `panic!` reachable from exported functions and
  resource methods.

## N11. The object's lifecycle is written down

- **Rule:** each crossing resource's doc comment states the grant it carries, who may hold it,
  what withdrawal does, and what each method does when the maker is gone.
- **Why:** people's own evaluation and certification read the WIT; behaviour not written there
  cannot be checked by anyone but the maker.
- **Check:** WIT alone: four statements per resource; a missing one is a finding.
