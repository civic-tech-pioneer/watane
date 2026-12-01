// DOM-only test of the ChatGPT group of Settings; executes the shipped script (TECHNICAL 19.1).
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const source = (await readFile(new URL('../../ui/settings-agents.js', import.meta.url), 'utf8'))
  .replace(/^import .*;$/gm, '');
const nodes = {};
for (const id of ['chatgpt-status', 'chatgpt-error', 'chatgpt-sign-in', 'chatgpt-sign-out',
  'claude-choose', 'claude-clear', 'claude-path', 'claude-status', 'claude-error']) {
  nodes[id] = { textContent: '', disabled: false, hidden: false };
}
globalThis.document = { getElementById: id => nodes[id] };
let finish;
globalThis.__call = () => new Promise((resolve, reject) => {
  finish = { resolve, reject };
});
const { agentSettingsView, setupAgentSettings } = await import(
  `data:text/javascript,${encodeURIComponent('const call = globalThis.__call;\n' + source)}`);

const view = { chatgpt: { signedIn: false, plan: null, error: null }, claude: null };
let current = view;
const refresh = async () => { agentSettingsView(current); };
setupAgentSettings(refresh);

// AC2: an error from an earlier attempt is gone when a new one starts, and stays gone.
current = { ...view, chatgpt: { ...view.chatgpt, error: 'sign-in refused: access_denied' } };
agentSettingsView(current);
assert.equal(nodes['chatgpt-error'].textContent, 'sign-in refused: access_denied');
const running = nodes['chatgpt-sign-in'].onclick();
assert.equal(nodes['chatgpt-error'].textContent, '');
assert.equal(nodes['chatgpt-status'].textContent, 'Finish signing in in your browser.');
agentSettingsView(current);
assert.equal(nodes['chatgpt-error'].textContent, '', 'a refresh during the attempt');

// AC2: the waiting line is gone as soon as the error shows.
finish.reject(new Error('sign-in refused: access_denied'));
await running;
assert.equal(nodes['chatgpt-error'].textContent, 'sign-in refused: access_denied');
assert.equal(nodes['chatgpt-status'].textContent, 'Not signed in');

// A retry after the error starts clean.
current = view;
const second = nodes['chatgpt-sign-in'].onclick();
assert.equal(nodes['chatgpt-error'].textContent, '');
finish.reject(new Error('ChatGPT did not allow watane to use your plan.'));
await second;
assert.equal(nodes['chatgpt-error'].textContent, 'ChatGPT did not allow watane to use your plan.');
assert.notEqual(nodes['chatgpt-status'].textContent, 'Finish signing in in your browser.');
