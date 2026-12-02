// This page listens only to the event that its own mod re-emits.
watane.on((message) => {
  if (message.type === 'event' &&
      message.from === 'follow' &&
      message.interface === 'mods:follow/events@0.1.0' &&
      message.function === 'followed') {
    document.getElementById('last').textContent = message.args.note;
  }
});
