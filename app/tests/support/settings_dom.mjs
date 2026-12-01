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
// The refresh after an attempt waits until the test lets it through.
let refreshed;
const refresh = () => new Promise(resolve => { refreshed = resolve; })
  .then(() => agentSettingsView(current));
setupAgentSettings(refresh);
const settle = () => new Promise(resolve => setTimeout(resolve, 0));

// AC2: an error from an earlier attempt is gone when a new one starts, and stays gone.
current = { ...view, chatgpt: { ...view.chatgpt, error: 'sign-in refused: access_denied' } };
agentSettingsView(current);
assert.equal(nodes['chatgpt-error'].textContent, 'sign-in refused: access_denied');
const running = nodes['chatgpt-sign-in'].onclick();
assert.equal(nodes['chatgpt-error'].textContent, '');
assert.equal(nodes['chatgpt-status'].textContent, 'Finish signing in in your browser.');
agentSettingsView(current);
assert.equal(nodes['chatgpt-error'].textContent, '', 'a refresh during the attempt');

// AC2: the waiting line is gone as soon as the error shows, before the refresh answers.
finish.reject(new Error('ChatGPT answered for another client.'));
await settle();
assert.equal(nodes['chatgpt-error'].textContent, 'ChatGPT answered for another client.');
assert.equal(nodes['chatgpt-status'].textContent, 'Not signed in');
// The view model's earlier error does not replace the attempt's own.
refreshed();
await running;
assert.equal(nodes['chatgpt-error'].textContent, 'ChatGPT answered for another client.');
agentSettingsView(current);
assert.equal(nodes['chatgpt-error'].textContent, 'ChatGPT answered for another client.');

// A retry after the error starts clean.
current = view;
const second = nodes['chatgpt-sign-in'].onclick();
assert.equal(nodes['chatgpt-error'].textContent, '');
finish.reject(new Error('ChatGPT did not allow watane to use your plan.'));
await settle();
assert.equal(nodes['chatgpt-error'].textContent, 'ChatGPT did not allow watane to use your plan.');
assert.equal(nodes['chatgpt-status'].textContent, 'Not signed in');
refreshed();
await second;

// A failed attempt over a signed-in view keeps that status, not the waiting line.
current = { ...view, chatgpt: { signedIn: true, plan: 'plus', error: null } };
agentSettingsView(current);
const third = nodes['chatgpt-sign-in'].onclick();
finish.reject(new Error('The sign-in state did not match.'));
await settle();
assert.equal(nodes['chatgpt-status'].textContent, 'Signed in with ChatGPT · plus');
refreshed();
await third;

// A sign-in with no plan shows no separator and no null (S238).
agentSettingsView({ ...view, chatgpt: { signedIn: true, plan: null, error: null } });
assert.equal(nodes['chatgpt-status'].textContent, 'Signed in with ChatGPT');

// A sign-out that works lets the view model's error show again.
current = { ...view, chatgpt: { ...view.chatgpt, error: 'the account file is not private' } };
const out = nodes['chatgpt-sign-out'].onclick();
finish.resolve();
await settle();
refreshed();
await out;
assert.equal(nodes['chatgpt-error'].textContent, 'the account file is not private');
