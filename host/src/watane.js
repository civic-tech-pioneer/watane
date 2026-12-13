// watane.js: the page side of a watane mod. It reaches only its own mod.
(() => {
  const handlers = new Set();
  const pending = new Map();
  let socket = null;
  let opening = null;
  let connection = null;
  let sequence = 0;
  let retry = null;
  class WataneError extends Error {
    constructor(code, message, limit) {
      super(message);
      this.name = 'WataneError';
      this.code = code;
      this.limit = limit;
    }
  }
  const disconnected = () => new WataneError('connection', 'The page connection closed');
  const dispatch = (message) => {
    if (message.type === 'connection') {
      const previous = connection;
      connection = message.id;
      if (previous === null) return;
      message = { type: 'connection', id: message.id, previous };
    }
    if (message.type === 'reload') { location.reload(); return; }
    for (const handler of handlers) {
      try { handler(message); } catch (error) { console.error(error); }
    }
  };
  const open = () => {
    if (socket && socket.readyState === WebSocket.OPEN) return Promise.resolve(socket);
    if (opening) return opening;
    if (retry !== null) { clearTimeout(retry); retry = null; }
    const url = new URL('/channel', location.href);
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
    let channel;
    try { channel = new WebSocket(url); } catch (error) { return Promise.reject(error); }
    socket = channel;
    opening = new Promise((resolve, reject) => {
      channel.onopen = () => {
        opening = null;
        dispatch({ type: 'changed' });
        resolve(channel);
      };
      channel.onerror = () => {
        if (opening) { opening = null; reject(disconnected()); }
        channel.close();
      };
      channel.onclose = () => {
        if (opening) { opening = null; reject(disconnected()); }
        if (socket === channel) socket = null;
        for (const [id, call] of pending) {
          if (call.channel === channel) { pending.delete(id); call.reject(disconnected()); }
        }
        if (handlers.size && retry === null) {
          retry = setTimeout(() => { retry = null; open().catch(() => {}); }, 1000);
        }
      };
      channel.onmessage = (event) => {
        let message;
        try { message = JSON.parse(event.data); } catch (error) { console.error(error); return; }
        if (message && Object.hasOwn(message, 'id') &&
            (Object.hasOwn(message, 'value') || Object.hasOwn(message, 'error'))) {
          const call = pending.get(String(message.id));
          if (!call || call.channel !== channel) return;
          pending.delete(String(message.id));
          if (Object.hasOwn(message, 'value')) call.resolve(message.value);
          else {
            const error = message.error || { code: 'internal', message: 'Call failed' };
            call.reject(new WataneError(error.code, error.message, error.limit));
          }
        } else if (message && (message.type === 'stream' || message.type === 'stream-end' ||
                               message.type === 'future')) {
          // A WebSocket may deliver the next frame before the promise returned by
          // call() has finished adopting its reply. Let the caller's await resume
          // before notifying it about data for the newly named handle.
          setTimeout(() => dispatch(message), 0);
        } else dispatch(message);
      };
    });
    return opening;
  };
  const ordinaryCall = async (fn, args) => {
    const response = await fetch('/call', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ fn, args }),
    });
    const body = await response.json().catch(() => null);
    if (response.ok && body && Object.hasOwn(body, 'value')) return body.value;
    const error = (body && body.error) || { code: 'internal', message: 'HTTP ' + response.status };
    throw new WataneError(error.code, error.message, error.limit);
  };
  window.watane = Object.freeze({
    WataneError,
    async call(fn, args) {
      const values = args ?? null;
      let channel;
      try { channel = await open(); } catch (_) { return ordinaryCall(fn, values); }
      const id = String(++sequence);
      return new Promise((resolve, reject) => {
        pending.set(id, { channel, resolve, reject });
        try { channel.send(JSON.stringify({ id, fn, args: values })); }
        catch (_) { pending.delete(id); reject(disconnected()); }
      });
    },
    on(handler) {
      handlers.add(handler);
      open().catch(() => {});
      return () => handlers.delete(handler);
    },
  });
})();
