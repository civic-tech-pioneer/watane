// A visible result for the S443 real-app acceptance test.
const chunks = [];
let readStream = null;
let holdStream = null;
const early = new Map();
function show(message) {
  if (message.stream === holdStream) {
    if (message.type === 'stream') {
      document.getElementById('hold-chunks').textContent = String.fromCharCode(...message.value);
    } else if (message.type === 'stream-end') {
      document.getElementById('hold-end').textContent = 'ended';
    }
  } else if (message.stream === readStream) {
    if (message.type === 'stream') {
      chunks.push(String.fromCharCode(...message.value));
      document.getElementById('chunks').textContent = chunks.join(',');
    } else if (message.type === 'stream-end') {
      document.getElementById('end').textContent = 'ended';
    }
  } else {
    const queued = early.get(message.stream) || [];
    queued.push(message);
    early.set(message.stream, queued);
  }
}
function accept(id) {
  for (const message of early.get(id) || []) show(message);
  early.delete(id);
}
document.getElementById('start').addEventListener('click', async () => {
  chunks.length = 0;
  document.getElementById('chunks').textContent = '';
  document.getElementById('end').textContent = '';
  readStream = (await watane.call('api.read')).stream;
  accept(readStream);
});
document.getElementById('hold').addEventListener('click', async () => {
  document.getElementById('hold-chunks').textContent = '';
  document.getElementById('hold-end').textContent = '';
  holdStream = (await watane.call('api.hold')).stream;
  accept(holdStream);
});
watane.on((message) => {
  if (message.type === 'stream' || message.type === 'stream-end') show(message);
});
