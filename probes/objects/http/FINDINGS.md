# O5 findings: a wasi:http@0.3 request and response move between two mods' stores

Status: probe run 2026-12-13 on Wasmtime, wasmtime-wasi and wasmtime-wasi-http =51.0.1 (features
as `host/Cargo.toml` and A1); guest wit-bindgen 0.63.0, rustc 1.100.0, `wasm32-wasip3`. Upstream
is a fake transport inside `WasiHttpHooks::send_request`; no network. Written by the probe
subagent; saved by the sync session. Code: `Cargo.toml`, `src/main.rs`, `guest/` beside this file.

## Verdict: held

Bytes arrived in order on both legs at 200 KiB and 2 MiB, each leg in more than one read. The
send was checked against B's grant, not A's.

## Probe

One guest component, instantiated twice: store A granted `a-only.test`, store B (the gateway)
granted `upstream.test`.

- `run-a(authority, size, mode)`: A builds a POST (`x-from: mod-a`), writes the body as a
  `stream<u8>` in 8 KiB writes (byte i = i mod 251) while sending, in mode `direct` (A calls
  `client.send`), `relay` (host import `probe:objects/relay.forward: async func(req: request) ->
  result<response, string>`) or `relay-copy` (B copies the body through its own memory). A reads
  the response in reads of up to 16 KiB and checks every byte.
- `gateway(req)`: B clones the headers and appends `x-api-key: secret-of-mod-b`, consumes the
  body, builds a new request with the same body stream and trailers, sends, returns the response.
  With feature `copy`, B copies the body in 4 KiB reads in a `spawn_local` task.
- Host: one `Store` per mod; B's store on its own thread in one long `run_concurrent`. Each
  store's hook allows HTTPS only to an exact granted host and logs the store's name. The fake
  upstream checks request order and echoes each byte XOR 0xA5, frame by frame.
- Relay (`func_wrap_concurrent`): in A, `table.delete(Resource<p3::Request>)` then
  `p3::Request::into_http`; channel to B's thread; in B, `p3::Request::from_http` then
  `table.push`; call `gateway`; in B, delete the response and `Response::into_http`; in A,
  `Response::from_http` and `table.push`. Transmission-result futures linked with oneshots.

## Evidence (run)

```sh
export CARGO_TARGET_DIR=$PWD/probes/objects/http/target
cargo build --manifest-path probes/objects/http/guest/Cargo.toml --release --target wasm32-wasip3 --offline
cargo build --manifest-path probes/objects/http/guest/Cargo.toml --release --target wasm32-wasip3 --offline --features copy
cargo build --manifest-path probes/objects/http/Cargo.toml --release --offline
probes/objects/http/target/release/o5-http probes/objects/http/target/guest-copy.wasm    # exit 0, 5/5 PASS
probes/objects/http/target/release/o5-http probes/objects/http/target/guest-plain.wasm   # exit 0, scenario 5 SKIP
O5_SIZE=2097152 probes/objects/http/target/release/o5-http probes/objects/http/target/guest-copy.wasm  # exit 0
```

At 200 KiB:
- 1 relay A→B→`upstream.test` (B granted, A not): B's hook ALLOW with `x-from=mod-a` and
  `x-api-key`; request 204800 bytes in 25 frames in order; response 204800 bytes in 25 reads in
  order.
- 2 direct A→`upstream.test`: A's hook DENY (`HttpRequestDenied`).
- 3 relay A→B→`a-only.test`: B's hook DENY.
- 4 direct A→`a-only.test` (control): ALLOW, in order.
- 5 relay-copy: 50 frames of 4 KiB, in order.

At 2 MiB: scenario 1 256 frames/reads in order, 7.0 ms; scenario 5 512 frames, 7.9 ms; 2 and 3
denied. The response was inserted into A's table before the upstream finished reading the request
body, so both bodies streamed at once. Transmission results came back across both stores.

## Representation in wasmtime-wasi-http 51.0.1

- `request` and `response` are host resources in each store's `ResourceTable`, public types
  `p3::{Request, Response}`.
- The body type `p3::body::Body` is crate-private: `Guest { StreamReader<u8>, FutureReader,
  result_tx }` (handles of one store) or `Host { UnsyncBoxBody, result_tx }` (no store). Because
  of the `Guest` form the host cannot move the object raw; it converts with the public
  `into_http` / `from_http`.
- `into_http` pipes the source store's stream into a tokio mpsc channel (1 chunk buffer); that
  pipe runs only while the source store runs.
- `Body::new_guest` turns a host-made stream back into a `Host` body, so in scenario 1 the bytes
  did not enter B's memory (inferred from 8 KiB vs 4 KiB frames; not instrumented).
- This is A1's host-pipe pattern, done by wasi-http for `stream<u8>`: no generic `Val` reader
  needed.

## Cost and risk for the real host (inference)

- About 100 lines of relay code specific to these types; the host recognises them (e.g.
  `ResourceType::host::<p3::Request>()`), fitting the type special-casing of TECHNICAL 6.6 step 5.
- Store A must keep running while its request body is read; B while it makes or re-pipes a body.
  If the producing store stops, the dropped trailers sender maps to `HttpProtocolError` (source,
  not run).
- Hooks at the crossing: `into_http` applies the source store's scheme, Host-header and
  Content-Length handling; `from_http` the target store's forbidden-header filter. The relay drops
  `RequestOptions` (timeouts).
- Body bounds (`host/src/agent/http.rs` `MAX_BODY`, `BoundedBody`) apply at the sending store's
  hook, so B's limits govern; nothing bounds A's body at the relay.
- Move, not share: passing `own<request>` deletes A's entry; B gets a fresh rep.
- A forwarding gateway needs no `async-spawn`; one that transforms the body does, which needs
  `futures`, not in watane's allowlist (A1).
- wasi-http p3 is experimental upstream; `into_http`/`from_http` are public but not stable.

## Not run / open questions

1. A response body B makes itself (`response.new`).
2. A store stopping mid-body, and what the other mod sees (ties to O3).
3. Trailers (both were empty).
4. A real transport with pending I/O.
5. A declared Content-Length crossing stores.
6. Whose hooks and limits govern at the crossing; bounding A's body at the relay.
7. Concurrent relays into one store (served one at a time here; needs the A3 task model).
