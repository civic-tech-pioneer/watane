# watane: vision

watane is an empty host that people fill with their own mods. Makers write
mods with a coding agent of their choice. Each person publishes mods under
their own name, and other people find, use and extend them. Unlike an app
store or a platform, no operator sits in the middle.

## Why

People do not act well together on what they want and know. Their desires,
beliefs and intentions are scattered. Coordination is expensive, and the
platforms that make it cheaper also own it. We want higher levels of
collective intelligence: groups that notice what they need, know what is
true, and act on it together.

Collective rationality has two routes:
- **Explicit:** people state desires, beliefs, plans and evidence, and
  reason about them together.
- **Implicit (stigmergy):** people leave traces, such as software and data,
  and others pick up and extend those traces. A mod expresses what its
  maker wants and believes, without a debate.

watane serves the implicit route. It is a narrow substrate: mods that work
together, a safe way to run other people's work, and a way to find that
work. The explicit route arrives later as mods on this substrate. watane
stays thin: the mods do the work wherever they can, and watane adds only
what mods cannot do for themselves.

Two changes make this possible now. Agents bring the cost of software close
to zero, so anyone can use software to express an intention. Sharing and
running a stranger's code no longer needs an operator or blind trust.

## Goals

- **V1 Own environment.** Each person shapes watane into the tool they
  need. It starts empty and contains only what the person adds. It is one
  environment for each person, not a set of applications, and it opens
  where the person chooses.
- **V2 Stigmergy.** A maker's published mod is a trace that other people
  can find, run, compose with and derive from. Work builds on work.
- **V3 Cheap making.** An agent turns a description of a need into a
  working mod. A person does not need to program to make or change a mod.
- **V4 No center.** Nobody needs a watane operator or a watane account to
  publish, find, install or trust a mod. A maker publishes wherever they
  choose, without trusting that place.
- **V5 Safe by default.** A person can run a stranger's mod under
  fine-grained permissions that watane enforces, so they keep a clear view of,
  and control over, what each mod can do with their data and with the
  authority of their other mods. Each authority is explicit, minimal and
  visible, and the person can withdraw it. Where a safer way to give a mod
  what it needs exists, the person sees it and is steered toward it; the
  stronger grant stays their choice. Beyond that, each person sets their
  own appetite for risk, and watane gives them the tools to manage it.
- **V6 Chosen trust.** Trust comes from the people that each person
  chooses. No global authority decides what is good. Anyone can evaluate a
  mod and vouch for it; each person decides whose evaluations to trust.
- **V7 Path to explicit collective rationality.** People can later reason
  together explicitly, exchanging what they want, believe and know through
  mods on watane.

## Non-goals

- **VB1** watane is not an app store. Nobody curates, ranks or removes mods
  for everyone.
- **VB2** watane is not an operating system: it runs on one and replaces
  none of it.
- **VB3** watane has no token, payment or allocation mechanism.
- **VB4** watane itself does not carry what people want, believe and know
  to each other: mods do. It moves only mods.
- **VB5** watane does not bound how much of the device a mod uses: a person
  who finds a mod using it badly quits watane and removes the mod.

## Trade-offs

- V3 beats V5 for protections against how much of the device a mod uses
  (VB5): watane adds such a protection only when its benefit outweighs the
  complexity it brings to every mod and every integration.

## Priorities

1. **Make.** A person gets a working mod by asking their coding agent (V3).
2. **Run together.** A person uses several mods together in one place
   (V1, V2).
3. **Publish.** A maker shares a mod with anyone who has its link (V2, V4).
4. **Find.** A person finds the mods of others by describing a need
   (V2, V4).
5. **Build on.** A maker builds a new mod on an existing one, and the
   origin stays visible (V2, V3).
6. **Agents.** Mods run agents on the person's own AI subscription, only
   with their consent for each folder and tool (V3, V5).
7. **Own machines.** A person's own machines stay in step with each other
   without a service that someone else runs (V1, V4).
8. **Extension points.** A mod gathers contributions from the mods the
   person allowed, such as the entries of a menu (V1, V2).
9. **Own manager.** A person manages their mods through a mod of their
   choice, and still approves each new authority (V1, V5).

## Success

Each of these happens without a participant creating an account or relying
on a service that someone else runs:

1. A person asks their coding agent for a mod and tries it in a preview in
   the same session.
2. The person installs it beside other mods and uses them together.
3. The person publishes the mod. A second person installs it from a link
   and uses it.
4. A third person finds it by describing a need, and installs it.
5. That person derives a new mod from it, or builds on its interface, and
   publishes the result. The derivation is visible.
6. A mod runs an agent in a folder the person agreed to, and the person
   denies one of its asks; the agent goes on without it.
7. A mod published on one of the person's machines appears on another of
   their machines within seconds.
8. A mod shows the entries that two other mods give it, and an entry is gone
   once the person withdraws that mod's grant.
9. A managing mod turns a mod off at once, and its request to install
   another waits for the person's yes.

## Later

Each waits until the priorities above work, unless it names what else it
waits for.

- Audits and trust policies: choosing whose evaluations to trust (V6).
- Bounds on a mod's execution and its use of the device, as further means
  for a person's appetite for risk (V5).
- Exchange directly with friends and strangers, once a person's own
  machines stay in step.
- A way for people to steer coding agents from inside watane, which waits
  until mods can run agents.
- The statements between people of V7.
- Private channels, and live sessions of several people.
