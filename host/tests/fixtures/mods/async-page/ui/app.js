// A visible result for the S443 real-app acceptance test.
const chunks = [];
document.getElementById('start').addEventListener('click', async () => {
  chunks.length = 0;
  document.getElementById('chunks').textContent = '';
  document.getElementById('end').textContent = '';
  await watane.call('api.read');
});
watane.on((message) => {
  if (message.type === 'stream') {
    chunks.push(String.fromCharCode(...message.value));
    document.getElementById('chunks').textContent = chunks.join(',');
  }
  if (message.type === 'stream-end') {
    document.getElementById('end').textContent = 'ended';
  }
});
