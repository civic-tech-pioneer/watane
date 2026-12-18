import { call } from './ipc.js';
import { signTitle, checkedLabel, partyLabel, askerLabel, manageTitle, visibleScope } from './words.js';

const approve = document.querySelector('#approve');
const deny = document.querySelector('#deny');
const stop = document.querySelector('#stop');
const main = document.querySelector('main');
const grants = [];
let timer;
let view;
let submitting = false;
let gateReady = false;
let choice = null;
function updateApprove() {
  approve.disabled = !gateReady || submitting || (view?.request.kind === 'pick' && choice === null);
}

function disarm() {
  clearTimeout(timer);
  gateReady = false;
  updateApprove();
}
function arm() {
  disarm();
  deny.focus();
  timer = setTimeout(() => {
    gateReady = document.hasFocus();
    updateApprove();
  }, 800);
}
window.addEventListener('blur', disarm);
window.addEventListener('focus', arm);

function text(parent, tag, value) {
  const node = document.createElement(tag);
  node.textContent = value;
  parent.append(node);
  return node;
}
function grantText(grant) {
  return grant.short ? `${grant.text} · ${grant.short}` : grant.text;
}
function grantDetails(parent, grant) {
  if (grant.request_scope != null) {
    text(parent, 'p', `${grant.approved_request_scope != null && grant.approved_request_scope !== grant.request_scope ? 'Proposed request scope' : 'Request scope shown to the provider'}. The provider may choose whether to honour it.`);
    const scope = text(parent, 'pre', visibleScope(grant.request_scope));
    scope.dir = 'ltr'; scope.className = 'request-scope';
  }
  if (grant.approved_request_scope != null && grant.approved_request_scope !== grant.request_scope) {
    text(parent, 'p', 'Previously approved request scope:');
    const scope = text(parent, 'pre', visibleScope(grant.approved_request_scope));
    scope.dir = 'ltr'; scope.className = 'request-scope';
  }
  if (grant.kind === 'env') text(parent, 'p', `Matching names now: ${(grant.env_names || []).join(', ') || 'none'}. Values are not shown.`);
}
function party(p) {
  return partyLabel(p);
}
async function answer(allow, stopAsks = false) {
  if (!view || submitting || (allow && approve.disabled)) return;
  submitting = true;
  disarm();
  deny.disabled = true;
  stop.disabled = true;
  try {
    const withheld = allow ? grants.filter(g => !g.input.checked).map(g => ({local: g.local, key: g.key})) : [];
    await call('consent_answer', {id: view.id, approve: allow, withheld, choice: allow ? choice : null, ...(stopAsks ? {stop: true} : {})});
  } catch (e) {
    text(document.querySelector('#error'), 'span', e.message || String(e));
    submitting = false;
    deny.disabled = false;
    stop.disabled = false;
    arm();
  }
}
deny.onclick = () => answer(false);
stop.onclick = () => answer(false, true);
approve.onclick = () => answer(true);

try {
  view = await call('consent_get');
  if (view) {
    document.querySelector('.mark').textContent = view.mark;
    const request = view.request;
    document.querySelector('h1').textContent = request.kind === 'agent' ? view.title : request.kind === 'read' ? `${request.asked_by.name} asks to read ${request.link}` : request.kind === 'manage' ? manageTitle(request) : request.kind === 'config_save' ? 'Save your configuration?' : request.kind === 'install' && request.import ? `Import a saved configuration (${request.mods.length} mod${request.mods.length === 1 ? '' : 's'})` : request.kind === 'install' ? (request.mods.length === 1 ? (request.mods[0].replaces ? `Update ${request.mods[0].name} to ${request.mods[0].version}` : `Install ${request.mods[0].name}`) : `Install ${request.mods.length} mods`) : request.kind === 'pick' ? `Choose a mod for ${request.consumer}` : request.kind === 'join' ? 'Pair a machine' : request.kind === 'mod_sign' ? `Sign bytes for ${request.name}?` : request.kind === 'reach' ? (request.what === 'relay' ? 'Use a relay' : 'Turn on the DHT') : signTitle(request.statement);
    const heading = document.querySelector('h1').textContent;
    deny.title = `Deny: ${heading}`;
    deny.setAttribute('aria-label', deny.title);
    stop.hidden = !request.asked_by;
    if (request.asked_by) {
      stop.textContent = `Deny and stop asks from ${request.asked_by.name}`;
      text(main, 'p', `Asked by ${askerLabel(request.asked_by)}, which manages your mods`);
    }
    if (request.kind === 'read') {
      text(main, 'p', `To install ${request.release}, this home reads the channel of this link. It has not read it before.`);
    } else if (request.kind === 'manage') {
      const target = request.target;
      text(main, 'h2', target.name);
      text(main, 'p', target.version);
      text(main, 'p', target.publisher ? `by ${party(target.publisher)}` : 'local');
      if (request.action === 'grant' && request.grant) {
        text(main, 'p', grantText(request.grant));
        grantDetails(main, request.grant);
      }
      if (request.action === 'remove' || request.action === 'remove_data') {
        text(main, 'p', request.action === 'remove' ? 'Its data is kept. Installing it again brings it back.' : 'Its data is deleted. This cannot be undone.');
        if (request.action === 'remove_data' && request.folder_files) text(main, 'p', 'This also deletes the files in its Watane folder.');
        if (request.users.length) text(main, 'p', `Used by: ${request.users.join(', ')}`);
      }
    } else if (request.kind === 'config_save') {
      text(main, 'p', `Identity: ${request.identity}`);
      text(main, 'p', `Configuration id: ${request.id}`);
      text(main, 'p', `Created: ${new Date(request.created_ms).toISOString()}`);
      text(main, 'p', `BLAKE3: ${request.digest}`);
      text(main, 'p', 'The file records exactly these releases, the grants you allowed and their connections. Anyone holding it can see what you installed.');
      for (const mod of request.entries) {
        const section = document.createElement('section');
        main.append(section);
        text(section, 'h2', mod.name);
        text(section, 'p', `${mod.slug} ${mod.version} — ${mod.release}`);
        for (const edge of mod.edges || []) text(section, 'p', edge);
        for (const grant of mod.grants) text(section, 'p', `${grant.granted ? 'Allowed' : 'Withheld'}: ${grantText(grant)}`);
      }
    } else if (request.kind === 'install') {
      if (request.import) {
        const file = request.import;
        text(main, 'p', file.verified ? `A file signed by ${file.signer}, created ${new Date(file.created_ms).toISOString()}, signature verified.` : `A file naming ${file.signer}, created ${new Date(file.created_ms).toISOString()}. It is not trusted: everything below needs your approval.`);
        if (file.notice) text(main, 'p', file.notice);
        for (const pin of file.missing) text(main, 'p', `Not available: ${pin.release} — ${pin.cause}`);
        for (const name of file.absent) text(main, 'p', `Installed here and not in the file: ${name}. It stays installed.`);
        const shown = new Set(file.missing.map(pin => `${pin.release}: ${pin.cause}`));
        for (const line of file.differences) if (!shown.has(line)) text(main, 'p', `Differs: ${line}`);
        text(main, 'p', 'Approving also follows each pinned channel for updates.');
      }
      if (request.by_program) text(main, 'p', 'Asked by a program on this device');
      for (const label of request.following || []) text(main, 'p', `Approving also follows ${label} for updates.`);
      if (request.mods.some(mod => mod.object_methods_without_gone?.length)) {
        text(main, 'p', "If the maker disappears, a call to an object method without gone ends the holder's instance; a later call restarts it.");
      }
      for (const mod of request.mods) {
        const section = document.createElement('section');
        main.append(section);
        text(section, 'h2', mod.name);
        text(section, 'p', mod.version);
        text(section, 'p', mod.publisher ? `${mod.slug} ${mod.version} by ${party(mod.publisher)} · signature verified — ${mod.release}` : 'local');
        if (mod.origin) text(section, 'p', `made from ${mod.origin} (the publisher says so)`);
        for (const bind of mod.binds || []) text(section, 'p', bind);
        for (const edge of mod.edges || []) text(section, 'p', edge);
        if (mod.replaces) text(section, 'p', `replaces ${mod.replaces}`);
        if (mod.becomes_main) text(section, 'p', `${mod.name} opens when watane starts, in place of the manager.`);
        if (mod.object_methods_without_gone?.length) {
          text(section, 'p', `Object methods without gone: ${mod.object_methods_without_gone.join(', ')}.`);
        }
        for (const grant of mod.grants) {
          if (grant.held) {
            text(section, 'p', `Current: ${grantText(grant)} — ${grant.granted ? 'granted' : 'withdrawn'}.`);
            grantDetails(section, grant);
            continue;
          }
          const label = document.createElement('label');
          const input = document.createElement('input');
          input.type = 'checkbox';
          input.checked = !grant.previously_withdrawn && (!['picked-folder', 'followed-read', 'env'].includes(grant.kind) || (!grant.new && !grant.kept));
          if (request.import?.withheld.some(w => w.local === mod.local && w.key === grant.key)) input.checked = false;
          label.append(input);
          text(label, 'span', `Allow: ${grantText(grant)}${grant.kept ? ' · data kept from before' : grant.new ? ' · new' : ''}`);
          section.append(label);
          grantDetails(section, grant);
          if (grant.optional) text(section, 'p', 'Optional: this mod can install without this grant. Features that need it may be unavailable.');
          if (!grant.optional && grant.affected?.length) {
            const warning = text(section, 'p', `Without this grant, these mods may not work: ${grant.affected.join(', ')}.`);
            warning.hidden = input.checked;
            input.onchange = () => { warning.hidden = input.checked; };
          }
          if (grant.kind === 'picked-folder' && (grant.new || grant.kept)) text(section, 'p', grant.kept ? 'Your folder and its files were kept from before. Allowing this mod brings them back.' : 'Watane will make a new empty folder for this mod.');
          grants.push({input, local: mod.local, key: grant.key});
        }
        for (const provider of mod.uses) text(section, 'p', `uses ${provider}`);
        for (const provider of mod.agents_via || []) text(section, 'p', `Uses Claude Code through ${provider}.`);
      }
    } else if (request.kind === 'pick') {
      approve.textContent = 'Use this mod';
      text(main, 'p', `${request.provider} is not available: ${request.cause}`);
      for (const candidate of request.candidates) {
        const label = document.createElement('label');
        const input = document.createElement('input');
        input.type = 'radio';
        input.name = 'candidate';
        input.value = candidate.choice;
        input.onchange = () => {
          choice = candidate.choice;
          updateApprove();
        };
        label.append(input);
        text(label, 'strong', `${candidate.name} ${candidate.version}`);
        text(label, 'p', candidate.summary);
        text(label, 'p', `by ${party(candidate.publisher)} · signature verified`);
        if (candidate.origin) text(label, 'p', `made from ${candidate.origin} (the publisher says so)`);
        if (candidate.installed) text(label, 'p', 'installed');
        text(label, 'p', checkedLabel({checkedAt: candidate.checked_at, uncheckedSince: null}));
        main.append(label);
      }
    } else if (request.kind === 'mod_sign') {
      text(main, 'p', `Asked by ${request.name} (${request.origin})`);
      text(main, 'p', `Asker identity: ${request.asker}`);
      if (request.origin_client) text(main, 'p', `From agent tool ${request.origin_client}`);
      text(main, 'p', `Purpose: ${request.purpose}`);
      text(main, 'p', `Bytes: ${request.length}`);
      text(main, 'p', `BLAKE3: ${request.digest}`);
      text(main, 'p', 'Anyone given this signature can show that you signed these bytes, even after you remove the grant.');
    } else if (request.kind === 'agent') {
      text(main, 'p', view.question);
      if (request.what.kind === 'skill_change' && request.what.summary !== null) {
        text(main, 'p', 'Summary supplied by the agent:');
        const summary = text(main, 'pre', request.what.summary);
        summary.dir = 'ltr'; summary.className = 'request-scope skill-summary';
      }
    } else if (request.kind === 'join' || request.kind === 'reach') {
      text(main, 'p', request.text);
      if (request.kind === 'join') text(main, 'h2', request.node);
    } else {
      text(main, 'p', party(request.signer));
      for (const detail of request.details) text(main, 'p', detail.label ? `${detail.label}: ${detail.value}` : detail.value);
    }
    arm();
    document.body.dataset.ready = 'true';
  }
} catch (e) {
  text(document.querySelector('#error'), 'span', e.message || String(e));
}
