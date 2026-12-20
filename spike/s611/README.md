# S611 host state.get profile

The tests make 30 reads of each stored value size: 200, 28,500, 52,000 and 96,000 bytes. `S611_TRACE` enables phase output. The native test exercises `State::transaction` and `Transaction::get` directly. The mod test installs the echo component, whose `s611-timed-read` export times `state::get` inside the guest. The default binding goes through JSON and dynamic component `Val`; `S611_TYPED=1` selects a throwaway typed `Vec<u8>` binding using the same store and fixture.

Commands (from the repository root):

```sh
S611_TRACE=1 cargo test -p watane-host --lib s611_native_state_get_profile -- --nocapture
S611_TRACE=1 cargo test -p watane-host --test it s611::profile_state_get_through_echo -- --nocapture
S611_TRACE=1 S611_TYPED=1 cargo test -p watane-host --test it s611::profile_state_get_through_echo -- --nocapture
```

`results/` contains the raw `S611` timing lines from those three runs. All times are nanoseconds. `state` fields cover snapshot/table open, redb lookup plus the first byte copy, then read bookkeeping including a second copy into the conflict map. `linker` fields cover the full state call, JSON array construction, then JSON-to-WIT `Val` decoding. The gap between their sum and the guest timer covers callback return, canonical ABI lowering into guest memory, and instrumentation overhead. The typed run measures the same guest boundary without JSON or dynamic `Val` conversion.

These are local debug host tests, not optimized CI or S607's cloud setup. The comparison isolates the growing step and estimates a fix's rate in this environment; it does not claim S607's exact wall time. Per-call stderr tracing adds a small fixed cost, especially visible at 200 bytes. Each call uses a fresh host transaction and mod instance, as in ordinary host calls; warmed reads avoid measuring database creation.
