# host edge: functional specification

What the edge capability of `host` does: what reaches the host from outside the mods: the HTTP server, pages and their events, tools over MCP, the local API, the confirmation the app answers, and the program `watane`. It offers the HTTP routes and the `Confirm` trait the app implements.
Ids keep their `HOST-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Fixtures are in TECHNICAL 13.1.

## 2. Requirements

### 2.1 The program (serves V3)

- **HOST-F-4** When the program `watane` listens, it must print exactly one JSON line on standard output, with the port and the mode, and in a preview the toolset address and its token. Traces: F-MAKE-4, F-MAKE-5, F-AGENT-2.

### 2.2 Pages (serves V2, V5)

- **HOST-F-11** The host must serve the page of each mod only on the origin of that mod, with a content policy that allows only that origin. Traces: F-RUN-4.
- **HOST-F-12** When a page calls a function, the host must accept the request only with the exact origin of that mod, and call only an export of that mod. Traces: F-RUN-4.
- **HOST-F-13** While a page listens for events, the host must send it a "changed" message after each call that changed the state of its mod, an "event" message for each event that its own mod emits, and a "reload" message after its mod is updated. Traces: F-RUN-4, F-RUN-6, J1.

### 2.3 Tools and tokens (serves V3, V5)

- **HOST-F-14** The host must offer each call of a toolset as one MCP tool, named `<local name>_<interface>_<function>`. Traces: F-AGENT-1, F-AGENT-3.
- **HOST-F-15** The host must accept an MCP request only with a live token for that toolset, and must take the agent handle from the token. Traces: F-AGENT-1, F-AGENT-2.
- **HOST-F-16** If a request to the local API or to MCP carries an `Origin` header, then the host must refuse it. Traces: F-RUN-4, F-AGENT-2.
- **HOST-F-17** In a participant home, the host must issue a token only when the app asks in its process. In a preview, the program `watane` must issue one token for the preview toolset. Traces: F-AGENT-2.
- **HOST-F-18** When a token is ended, the host must refuse each later request with it. Traces: F-AGENT-2.

### 2.4 Local API (serves V1)

- **HOST-F-38** The host must let the app add the routes of `dist` to the local API, on the same port and under the same guards. Traces: F-PUB-2, F-FIND-3.

## 3. Scenarios

- **HOST-S-1 Preview start** (HOST-F-1, 4, 5, 17). Given an empty directory D.
  When `watane --preview D --install <counter>` starts, then its first
  stdout line is a JSON object with `mode` "preview", a `port`, an `mcp`
  address ending in `/mcp/preview`, a `token` that starts with `wt_`, and
  one entry in `mods` with `local` "counter".
- **HOST-S-11 Page origin** (HOST-F-11, 12). When `POST /call` reaches the origin
  of `counter` with `Origin: http://echo.localhost:<port>`, then the answer
  is 403 with code `forbidden`. With the exact origin, it is 200.
- **HOST-S-12 Page content policy** (HOST-F-11). When `/` of a mod is fetched,
  then the answer has the `Content-Security-Policy` of `TECHNICAL.md`
  8.3, byte for byte.
- **HOST-S-13 Events stream** (HOST-F-13). Given a page listens to `/events` of
  `counter`. When `api.add` succeeds, then the stream sends
  `{"type":"changed"}`. When `api.get` succeeds, then it sends nothing
  within 500 ms. When a changed `counter` is installed again, then it sends
  `{"type":"reload"}`.
- **HOST-S-14 Tools** (HOST-F-14, 15). Given toolset `t` lists `counter:api`. When
  `tools/list` is sent with a token for `t`, then the names are
  `counter_api_add`, `counter_api_add-then-fail`, `counter_api_get` and
  `counter_api_who`, in sorted order.
- **HOST-S-15 Token** (HOST-F-15, 16, 18). A request to `/mcp/t` without a token,
  with a token for another toolset, with an ended token, or with an
  `Origin` header, is refused with 401, 403, 401 and 403.
- **HOST-S-30 Extra routes** (HOST-F-38). Given the app adds `GET /api/hello`.
  Then it answers on the API host, a request to it with an `Origin` header
  gets 403, and the same path on a mod origin gets 404.
