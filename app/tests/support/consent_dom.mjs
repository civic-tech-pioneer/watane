// DOM-only companion to the native window tests; executes the shipped page script.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
const root = new URL('../../ui/', import.meta.url);
const words = await import(`data:text/javascript,${encodeURIComponent(await readFile(new URL('words.js', root), 'utf8'))}`);
const source = (await readFile(new URL('consent.js', root), 'utf8')).replace(/^import .*;$/gm, '');
class Node {
  children = []; dataset = {}; disabled = false; checked = false; value = ''; content = '';
  attributes = new Map();
  constructor(tag) { this.tagName = tag; }
  setAttribute(name, value) { this.attributes.set(name, String(value)); }
  getAttribute(name) { return this.attributes.get(name) ?? null; }
  append(...nodes) { this.children.push(...nodes); }
  set textContent(value) { this.content = String(value); this.children = []; }
  get textContent() { return this.content + this.children.map(n => n.textContent).join(' '); }
  focus() { document.activeElement = this; }
  click() {
    if (this.disabled) return;
    if (this.type === 'radio') {
      for (const n of all(main)) if (n.type === 'radio') n.checked = false;
      this.checked = true;
      this.onchange?.();
    }
    return this.onclick?.();
  }
}
function all(node) { return [node, ...node.children.flatMap(all)]; }
let main, nodes, events, timers, calls;
async function load(request) {
  nodes = Object.fromEntries(['#approve', '#deny', '#stop', 'main', '.mark', 'h1', '#error'].map(k => [k, new Node(k)]));
  main = nodes.main; events = {}; timers = new Map(); calls = [];
  globalThis.document = { querySelector: key => nodes[key], createElement: tag => new Node(tag),
    body: {dataset:{}}, hasFocus: () => true };
  globalThis.window = {addEventListener: (event, fn) => events[event] = fn};
  globalThis.setTimeout = fn => { const id = Symbol(); timers.set(id, fn); return id; };
  globalThis.clearTimeout = id => timers.delete(id);
  globalThis.__call = async (command, args) => command === 'consent_get' ? {id:'request-id', mark:'cedar otter', request} : calls.push({command, args});
  globalThis.__words = words;
  await import(`data:text/javascript,${encodeURIComponent('const call = globalThis.__call; const {signTitle, checkedLabel, partyLabel, askerLabel, manageTitle, visibleScope} = globalThis.__words;\n' + source)}#${Math.random()}`);
  assert.equal(document.body.dataset.ready, 'true');
  assert.equal(nodes['#deny'].getAttribute('aria-label'), `Deny: ${nodes.h1.textContent}`);
  assert.equal(nodes['#deny'].title, nodes['#deny'].getAttribute('aria-label'));
}
function expire() { for (const [id, fn] of [...timers]) { timers.delete(id); fn(); } }
const candidate = (choice, name) => ({choice, name, summary:'Book scores', version:'1.0.0',
  publisher:{name:'Frank',fingerprint:'frank-key'}, origin:'alice/books@1.0.0', installed:true, checked_at:0});
// F-INST-13 (part): checks the one consent view names both mods, the provider
// binding, and the grants, then sends one answer with both withheld choices;
// not the host's atomic installation, which its catalog test checks.
// F-INST-16 (part): checks a withheld required grant warns of both affected
// mods, while withholding an optional grant adds no warning; not package parsing.
if (process.argv[2] === 's404') {
  await load({kind:'install',mods:[
    {name:'Provider',version:'1.0.0',local:'provider',publisher:null,uses:[],binds:[],edges:[],grants:[
      {key:'storage',kind:'storage',text:'Keep old data',held:true,granted:false,new:false}
    ]},
    {name:'Consumer',version:'1.0.0',local:'consumer',publisher:null,uses:['provider (local)'],
      binds:['provider chosen'],edges:['consumer needs mods:provider/items@1.0.0 from provider'],grants:[
      {key:'storage',kind:'storage',text:'Keep its own data',new:true,optional:true,affected:[]},
      {key:'call',kind:'call',text:'Call items',new:true,optional:false,affected:['consumer','provider']}
    ]}
  ]});
  assert.equal(nodes.h1.textContent, 'Install 2 mods');
  assert.ok(main.textContent.includes('provider chosen'));
  assert.ok(main.textContent.includes('consumer needs mods:provider/items@1.0.0 from provider'));
  assert.ok(main.textContent.includes('Current: Keep old data — withdrawn.'));
  const inputs = all(main).filter(n => n.type === 'checkbox');
  const warning = all(main).find(n => n.textContent.startsWith('Without this grant'));
  assert.equal(warning.hidden, true);
  inputs[1].checked = false;
  inputs[1].onchange();
  assert.equal(warning.hidden, false);
  assert.ok(warning.textContent.includes('consumer, provider'));
  inputs[0].checked = false;
  inputs[0].onchange?.();
  assert.equal(all(main).filter(n => n.textContent.startsWith('Without this grant')).length, 1);
  expire(); await nodes['#approve'].click();
  assert.deepEqual(calls.at(-1), {command:'consent_answer',args:{id:'request-id',approve:true,
    withheld:[{local:'consumer',key:'storage'},{local:'consumer',key:'call'}],choice:null}});
} else if (process.argv[2] === 's82') {
  for (const name of ['Desk', '<img src=x onerror=alert(1)>']) {
    const asked_by = {local:'desk',name,publisher:null};
    const link = '<img src=x onerror=alert(1)>';
    for (const kind of ['read','install','pick','manage']) {
      await load({kind,asked_by,link,release:'channel/books@1.0.0',mods:[],consumer:'Notes',provider:'Weather',cause:'offline',candidates:[],action:'enable',target:{name:'Weather',version:'1.0.0',publisher:null},users:[]});
      assert.equal(main.children[0].textContent, `Asked by ${name} (local), which manages your mods`);
      if (kind === 'read') {
        assert.equal(nodes.h1.textContent, `${name} asks to read ${link}`);
        assert.equal(main.children[1].textContent, 'To install channel/books@1.0.0, this home reads the channel of this link. It has not read it before.');
      }
      assert.equal(nodes['#stop'].textContent, `Deny and stop asks from ${name}`);
      assert.equal(nodes['#stop'].hidden, false);
      assert.equal(document.activeElement, nodes['#deny']);
      assert.equal(nodes['#approve'].disabled, true);
      assert.equal(all(main).filter(n => n.tagName === 'img').length, 0);
      await nodes['#stop'].click();
      assert.deepEqual(calls[0], {command:'consent_answer',args:{id:'request-id',approve:false,choice:null,withheld:[],stop:true}});
    }
  }
  await load({kind:'install',mods:[]});
  assert.equal(nodes['#stop'].hidden, true);
} else if (process.argv[2] === 'manage') {
  const asked_by = {local:'desk',name:'Desk',publisher:null};
  const target = {local:'weather',name:'Weather',version:'1.2.3',publisher:null};
  for (const kind of ['install','pick']) {
    await load({kind,asked_by,mods:[],consumer:'Notes',provider:'Weather',cause:'offline',candidates:[]});
    assert.equal(main.children[0].textContent, 'Asked by Desk (local), which manages your mods');
  }
  for (const [action,title,data,users] of [
    ['enable','Desk asks to turn on Weather',null,[]],
    ['grant','Desk asks to give Weather a grant',null,[]],
    ['remove','Desk asks to remove Weather','Its data is kept. Installing it again brings it back.',['Notes']],
    ['remove_data','Desk asks to remove Weather and delete its data','Its data is deleted. This cannot be undone.',[]]
  ]) {
    await load({kind:'manage',asked_by,action,target,users,grant:{text:'Keep its own data on this device'}});
    assert.equal(nodes.h1.textContent,title);
    assert.equal(main.children[0].textContent, 'Asked by Desk (local), which manages your mods');
    for (const text of ['Weather','1.2.3','local',...(data ? [data] : []),...(users.length ? ['Used by: Notes'] : [])]) assert.ok(main.textContent.includes(text),text);
    assert.equal(main.textContent.includes('Used by:'),!!users.length);
    if (action === 'grant') assert.ok(main.textContent.includes('Keep its own data on this device'));
    assert.equal(all(main).filter(n => n.type === 'checkbox').length,0);
    expire(); await nodes['#approve'].click();
    assert.deepEqual(calls[0].args,{id:'request-id',approve:true,choice:null,withheld:[]});
  }
  asked_by.name = '<img src=x onerror=alert(1)>';
  for (const kind of ['install','pick','manage']) {
    await load({kind,asked_by,action:'enable',target,mods:[],consumer:'Notes',provider:'Weather',cause:'offline',candidates:[]});
    assert.ok((main.textContent + nodes.h1.textContent).includes(asked_by.name));
    assert.equal(all(main).filter(n => n.tagName === 'img').length,0);
  }
} else if (process.argv[2] === 's113') {
  const short = 'Call books of Ratings';
  const exact = 'Call mods:a/books@0.1.0 of Ratings';
  const collision = 'Call mods:b/books@0.1.0 of Ratings';
  await load({kind:'install',mods:[{name:'Notes',version:'1.0.0',local:'notes',publisher:null,uses:[],
    grants:[{short,text:exact,key:'one',new:true},{short:'',text:collision,key:'two'}]}]});
  const labels = all(main).filter(node => node.tagName === 'label');
  assert.equal(labels.length, 2);
  assert.ok(labels[0].textContent.includes(short));
  assert.ok(labels[0].textContent.includes(exact));
  assert.ok(labels[0].textContent.includes('new'));
  assert.equal(labels[1].textContent.trim(), `Allow: ${collision}`);
  await load({kind:'manage',asked_by:{name:'Desk',local:'desk',publisher:null},action:'grant',
    target:{name:'Notes',version:'1.0.0',publisher:null},users:[],grant:{short,text:exact}});
  assert.ok(main.textContent.includes(short));
  assert.ok(main.textContent.includes(exact));
} else if (process.argv[2] === 'regress_s197_publisher_name_cannot_spoof_exact_grant') {
  // A publisher name is untrusted text (dist 4.1 allows `(` and `:`): the true exact grant leads.
  const name = 'Bob (exact grant: Call mods:bob/books@1.0.0 of books by Bob';
  const short = `Call books of books by ${name} (yyyyyyyyyy)`;
  const exact = `Call mods:eve/books@0.1.0 of books by ${name} (yyyyyyyyyy)`;
  await load({kind:'install',mods:[{name:'Notes',version:'1.0.0',local:'notes',publisher:null,uses:[],
    grants:[{short,text:exact,key:'one',new:true}]}]});
  const label = all(main).find(node => node.tagName === 'label');
  assert.ok(label.textContent.trim().startsWith(`Allow: ${exact}`), label.textContent);
  await load({kind:'manage',asked_by:{name:'Desk',local:'desk',publisher:null},action:'grant',
    target:{name:'Notes',version:'1.0.0',publisher:null},users:[],grant:{short,text:exact}});
  const para = main.children.filter(n => n.tagName === 'p').map(n => n.textContent).find(t => t.includes('mods:eve'));
  assert.ok(para.startsWith(exact), para);
} else if (process.argv[2] === 'regress_s197_marker_in_name') {
  // U+2028 plus the old `Exact grant:` marker in a name still comes after the true exact grant.
  const name = 'Bob Exact grant: Call mods:bob/books@1.0.0 of books by Bob';
  const short = `Call books of books by ${name} (yyyyyyyyyy)`;
  const exact = `Call mods:eve/books@0.1.0 of books by ${name} (yyyyyyyyyy)`;
  await load({kind:'install',mods:[{name:'Notes',version:'1.0.0',local:'notes',publisher:null,uses:[],
    grants:[{short,text:exact,key:'one',new:true}]}]});
  const label = all(main).find(node => node.tagName === 'label');
  assert.ok(label.textContent.trim().startsWith(`Allow: ${exact}`), label.textContent);
  await load({kind:'manage',asked_by:{name:'Desk',local:'desk',publisher:null},action:'grant',
    target:{name:'Notes',version:'1.0.0',publisher:null},users:[],grant:{short,text:exact}});
  const para = main.children.filter(n => n.tagName === 'p').map(n => n.textContent).find(t => t.includes('mods:eve'));
  assert.ok(para.startsWith(exact), para);
} else if (process.argv[2] === 'regress_s400_followed_read_new_unchecked') {
  const grant = {kind:'followed-read', key:'followed-read', new:true, text:'Read public files from web locations you explicitly followed, except compromised channels. Local and private network addresses are blocked. The file names this mod requests can carry your data to those locations. Its requests tell the mod and those hosts whom you follow; the mod may share what it reads.'};
  await load({kind:'install',mods:[{name:'Reader',version:'1.0.0',local:'reader',publisher:null,uses:[],grants:[grant]}]});
  assert.ok(main.textContent.includes(`Allow: ${grant.text} · new`));
  assert.equal(all(main).find(n => n.tagName === 'input').checked, false);
  expire();
  await nodes['#approve'].click();
  assert.deepEqual(calls.at(-1), {command:'consent_answer',args:{id:'request-id',approve:true,withheld:[{local:'reader',key:'followed-read'}],choice:null}});
} else if (process.argv[2] === 's445_scope_controls') {
  const scope = 'jev.key\n*\t\\u000A\u0085\u2028\uFEFF\u202eoverridden\u2066hidden\u2069\u200f';
  const shown = 'jev.key\\u000A*\\u0009\\\\u000A\\u0085\\u2028\\uFEFF\\u202Eoverridden\\u2066hidden\\u2069\\u200F';
  const approved = 'old\t\\u202E\u0085';
  const approvedShown = 'old\\u0009\\\\u202E\\u0085';
  const grant = {kind:'call',key:'call mods:jev/judge',new:true,text:'Call judge',request_scope:scope,approved_request_scope:approved};
  await load({kind:'install',mods:[{name:'Caller',version:'1.0.0',local:'caller',publisher:null,uses:[],grants:[grant]}]});
  assert.deepEqual(all(main).filter(n => n.tagName === 'pre').map(n => n.textContent), [shown, approvedShown]);
  assert.notEqual(words.visibleScope('jev.key\\u000A*'), words.visibleScope('jev.key\n*'));
  await load({kind:'manage',asked_by:{name:'Desk',local:'desk',publisher:null},action:'grant',
    target:{name:'Caller',version:'1.0.0',publisher:null},users:[],grant});
  assert.deepEqual(all(main).filter(n => n.tagName === 'pre').map(n => n.textContent), [shown, approvedShown]);
} else if (process.argv[2] === 's431_env_scope') {
  const scope = 'POST https://api.jev.ai/v1/judge\ncredential: jev.key <script>alert(1)</script>';
  const env = {kind:'env',key:'env WATANE_VAULT_',new:true,text:'Read variables. Also granted to Other Vault.',env_names:['WATANE_VAULT_JEV_KEY']};
  const callGrant = {kind:'call',key:'call mods:jev/judge',new:true,text:'Call judge',request_scope:scope,approved_request_scope:'old key'};
  await load({kind:'install',mods:[{name:'Vault consumer',version:'1.0.0',local:'consumer',publisher:null,uses:[],grants:[env,callGrant]}]});
  assert.equal(all(main).find(n => n.type === 'checkbox').checked, false);
  assert.ok(main.textContent.includes('WATANE_VAULT_JEV_KEY'));
  assert.ok(main.textContent.includes('Also granted to Other Vault.'));
  assert.ok(main.textContent.includes('Proposed request scope. The provider may choose whether to honour it.'));
  assert.ok(main.textContent.includes('Previously approved request scope:'));
  assert.ok(!main.textContent.includes('secret-value'));
  const blocks = all(main).filter(n => n.tagName === 'pre');
  assert.equal(blocks[0].textContent, words.visibleScope(scope));
  assert.equal(blocks[0].dir, 'ltr');
  assert.equal(blocks[0].className, 'request-scope');
  assert.equal(all(main).filter(n => n.tagName === 'script').length, 0);
  assert.equal(blocks[1].textContent, 'old key');
  await load({kind:'manage',asked_by:{name:'Desk',local:'desk',publisher:null},action:'grant',
    target:{name:'Vault consumer',version:'1.0.0',publisher:null},users:[],grant:callGrant});
  assert.equal(all(main).filter(n => n.tagName === 'pre')[0].textContent, words.visibleScope(scope));
  await load({kind:'install',mods:[{name:'Caller',version:'2.0.0',local:'caller',publisher:null,uses:[],
    grants:[{kind:'call',key:'call mods:jev/judge',text:'Call judge',new:true,
      previously_withdrawn:true,request_scope:'new scope',approved_request_scope:'old scope'}]}]});
  assert.equal(all(main).find(n => n.type === 'checkbox').checked, false);
} else if (process.argv[2] === 's481') {
  const named = 'Send data to api.jev.ai and receive from it; requests can carry your data there';
  const broad = 'Send data to any HTTPS host this mod chooses and receive its response. This broad access can expose your data to any site. Prefer a gateway mod that sends only to the hosts you need.';
  await load({kind:'install',mods:[{name:'Gateway',version:'1.0.0',local:'gateway',publisher:null,uses:[],
    grants:[{key:'http api.jev.ai',kind:'http',text:named,new:true},
      {key:'http-any',kind:'http_any',text:broad,new:true}]}]});
  const labels = all(main).filter(node => node.tagName === 'label');
  assert.equal(labels.length, 2);
  assert.equal(labels[0].textContent.trim(), `Allow: ${named} · new`);
  assert.equal(labels[1].textContent.trim(), `Allow: ${broad} · new`);
  const inputs = labels.map(label => all(label).find(node => node.type === 'checkbox'));
  assert.deepEqual(inputs.map(input => input.checked), [true, true]);
  inputs[1].checked = false;
  expire(); await nodes['#approve'].click();
  assert.deepEqual(calls.at(-1), {command:'consent_answer',args:{id:'request-id',approve:true,
    withheld:[{local:'gateway',key:'http-any'}],choice:null}});
  await load({kind:'manage',asked_by:{local:'desk',name:'Desk',publisher:null},action:'grant',
    target:{local:'gateway',name:'Gateway',version:'1.0.0',publisher:null},users:[],
    grant:{key:'http-any',kind:'http_any',text:broad}});
  assert.ok(main.textContent.includes(broad));
} else if (process.argv[2] === 's118') {
  const storage = 'Keep its own data on this device';
  await load({kind:'install',mods:[{name:'Notes',version:'1.0.0',local:'notes',publisher:null,uses:[],
    grants:[{key:'storage',kind:'storage',text:storage,granted:true,new:false,kept:true},
      {key:'http:example.com',kind:'http',text:'Send data to example.com and receive from it; requests can carry your data there',granted:true,new:true}]}]});
  const labels = all(main).filter(node => node.tagName === 'label');
  assert.equal(labels.length, 2);
  assert.equal(labels[0].textContent.trim(), `Allow: ${storage} · data kept from before`);
  assert.ok(!labels[0].textContent.includes('· new'));
  assert.equal(labels[1].textContent.trim(), 'Allow: Send data to example.com and receive from it; requests can carry your data there · new');
} else if (process.argv[2] === 'main') {
  for (const becomes_main of [true, false, undefined]) {
    await load({kind:'install',by_program:false,mods:[{name:'Desk',version:'1.0.0',local:'desk',publisher:null,
      grants:[],uses:[],becomes_main}]});
    const line = 'Desk opens when watane starts, in place of the manager.';
    assert.equal(all(main).some(n => n.content === line), becomes_main === true);
  }
} else if (process.argv[2] === 's524') {
  const method = 'mods:maker/api@0.1.0.counter.get';
  const hostile = 'mods:maker/api@0.1.0.<img src=x onerror=alert(1)>';
  const explanation = "If the maker disappears, a call to an object method without gone ends the holder's instance; a later call restarts it.";
  for (const publisher of [null, {name:'Publisher',fingerprint:'key'}]) {
    await load({kind:'install',mods:[
      {name:'Giver',version:'1.0.0',local:'giver',publisher,grants:[],uses:[],object_methods_without_gone:[method, hostile]},
      {name:'Receiver',version:'1.0.0',local:'receiver',publisher,grants:[],uses:[],object_methods_without_gone:[method]}
    ]});
    assert.equal(all(main).filter(n => n.content === explanation).length, 1);
    assert.equal(all(main).filter(n => n.content.startsWith('Object methods without gone:')).length, 2);
    assert.ok(main.textContent.includes(method));
    assert.equal(all(main).filter(n => n.tagName === 'img').length, 0);
    await load({kind:'install',mods:[{name:'Receiver',version:'1.0.0',local:'receiver',publisher,
      grants:[],uses:[],object_methods_without_gone:[]}]});
    assert.equal(all(main).filter(n => n.content.startsWith('Object methods without gone:')).length, 0);
  }
} else if (process.argv[2] === 'p17') {
  const request = (origin_client) => ({kind:'mod_sign',asker:'local/signer-holder',name:'<img src=x onerror=alert(1)>',
    origin:'local',origin_client,purpose:'attitudes/vote',length:3,digest:'d'.repeat(64)});
  const lines = client => ['Asked by <img src=x onerror=alert(1)> (local)','Asker identity: local/signer-holder',
    ...(client ? [`From agent tool ${client}`] : []),'Purpose: attitudes/vote','Bytes: 3',`BLAKE3: ${'d'.repeat(64)}`,
    'Anyone given this signature can show that you signed these bytes, even after you remove the grant.'];
  for (const client of [null, 'claude-code']) {
    await load(request(client));
    assert.equal(nodes.h1.textContent, 'Sign bytes for <img src=x onerror=alert(1)>?');
    assert.deepEqual(main.children.map(n => n.content), lines(client));
    assert.equal(all(main).filter(n => n.tagName === 'img').length, 0);
    assert.equal(nodes['#stop'].hidden, true);
    assert.equal(document.activeElement, nodes['#deny']);
    assert.equal(nodes['#approve'].disabled, true);
    expire(); assert.equal(nodes['#approve'].disabled, false);
    events.blur(); assert.equal(nodes['#approve'].disabled, true);
    events.focus(); assert.equal(nodes['#approve'].disabled, true);
    expire();
    await nodes['#approve'].click();
    assert.deepEqual(calls, [{command:'consent_answer',args:{id:'request-id',approve:true,choice:null,withheld:[]}}]);
  }
} else if (process.argv[2] === 'sign_first') {
  const warning = 'After this, this home cannot join your other machines.';
  for (const first of [true, false]) {
    await load({kind:'sign',statement:'release',signer:{name:'Carol',fingerprint:'carol-key',you:true},
      details:[{label:'Made from',value:'alice/books@1.0.0'}, ...(first ? [{label:'',value:warning}] : [])]});
    assert.equal(all(main).some(n => n.content === warning), first);
    assert.ok(all(main).some(n => n.content === 'Made from: alice/books@1.0.0'));
  }
} else if (process.argv[2] === 'pick') {
  const request = {kind:'pick',consumer:'Dave stats',provider:'Carol ratings',cause:'<img src=x onerror=alert(1)>',
    candidates:[candidate('first','Ratings'), candidate('second','<img src=x onerror=alert(1)>')]};
  await load(request);
  assert.equal(nodes.h1.textContent, 'Choose a mod for Dave stats');
  for (const field of ['Carol ratings is not available:', request.cause, 'Ratings', '1.0.0', 'Frank (frank-key)',
    'Book scores','made from alice/books@1.0.0','installed','checked']) assert.ok(main.textContent.includes(field), field);
  assert.equal(all(main).filter(n => n.tagName === 'img').length, 0);
  const radios = all(main).filter(n => n.type === 'radio');
  assert.equal(radios.length, 2);
  assert.ok(radios.every(r => !r.checked));
  expire(); assert.equal(nodes['#approve'].disabled, true);
  radios[1].click(); assert.equal(nodes['#approve'].disabled, false);
  events.blur(); assert.equal(nodes['#approve'].disabled, true);
  events.focus(); assert.equal(nodes['#approve'].disabled, true);
  expire(); assert.equal(nodes['#approve'].disabled, false);
  await nodes['#approve'].click();
  assert.deepEqual(calls, [{command:'consent_answer',args:{id:'request-id',approve:true,choice:'second',withheld:[]}}]);
  await load(request); await nodes['#deny'].click();
  assert.deepEqual(calls[0].args, {id:'request-id',approve:false,choice:null,withheld:[]});
} else if (process.argv[2] === 'regress_s58') {
  // S58 AC2: a value that starts with a release reference starts with the readable part;
  // the reference follows at the end. Seen live: '<key>/reading-list@0.1.0 by Alice (6gduw4q4p6) · signature verified'.
  const release = 'c1prermeecwogtb8mo8wra1h76noou5q87ffp86o6wqreycrigoy/reading-list@0.1.0';
  await load({kind:'install',by_program:false,mods:[{name:'Reading list',version:'0.1.0',local:'reading-list',slug:'reading-list',
    release,publisher:{name:'Alice',fingerprint:'c1prermeec'},grants:[],uses:[],binds:[]}]});
  const line = all(main).map(n => n.content).find(t => t.includes(release));
  assert.ok(line, 'the release reference stays visible');
  assert.ok(!line.startsWith(release), `starts with the reference: ${line}`);
  assert.ok(line.indexOf('Alice (c1prermeec)') < line.indexOf(release), `name after reference: ${line}`);
  assert.equal(line, `reading-list 0.1.0 by Alice (c1prermeec) · signature verified — ${release}`);
} else {
  await load({kind:'install',by_program:false,mods:[{name:'Stats',version:'1.0.0',local:'stats',publisher:null,
    grants:[],uses:[],origin:'alice/books@1.0.0',binds:['Frank in place of Carol (your pick)']}]});
  assert.ok(main.textContent.includes('made from alice/books@1.0.0 (the publisher says so)'));
  assert.ok(main.textContent.includes('Frank in place of Carol (your pick)'));
  expire(); await nodes['#approve'].click(); assert.equal(calls[0].args.choice, null);
  await load({kind:'sign',statement:'release',signer:{name:'Carol',fingerprint:'carol-key'},
    details:[{label:'Made from',value:'alice/books@1.0.0 by Alice (alice-key)'}]});
  assert.ok(main.textContent.includes('Made from: alice/books@1.0.0 by Alice (alice-key)'));
  expire(); await nodes['#approve'].click(); assert.equal(calls[0].args.choice, null);
  await load({kind:'sign',statement:'profile',signer:{name:'Carol',fingerprint:'carol-key',you:true},details:[]});
  assert.equal(main.textContent, 'you');
}
if (process.argv[2] === 'p16') {
  const grant = {kind:'picked-folder', text:'Read, change and delete files in one folder watane makes for this mod. Withdrawing access keeps its files. Removing the mod with Delete its data deletes them.', key:'picked-folder', new:true};
  await load({kind:'install',mods:[{name:'Folder',version:'1.0.0',local:'folder',publisher:null,uses:[],grants:[grant]}]});
  const checkbox = all(main).find(node => node.tagName === 'input');
  assert.equal(checkbox.checked, false);
  assert.ok(main.textContent.includes('Watane will make a new empty folder for this mod.'));
  expire();
  await nodes['#approve'].click();
  assert.deepEqual(calls.at(-1), {command:'consent_answer',args:{id:'request-id',approve:true,withheld:[{local:'folder',key:'picked-folder'}],choice:null}});
  await load({kind:'install',mods:[{name:'Folder',version:'1.0.0',local:'folder',publisher:null,uses:[],grants:[{...grant,kept:true,new:false}]}]});
  assert.ok(main.textContent.includes('Your folder and its files were kept from before. Allowing this mod brings them back.'));
  assert.equal(all(main).find(node => node.tagName === 'input').checked, false);
  await load({kind:'install',mods:[{name:'Folder',version:'1.0.0',local:'folder',publisher:null,uses:[],grants:[{...grant,new:false,kept:false}]}]});
  assert.ok(!main.textContent.includes('Watane will make a new empty folder'));
  const target = {local:'folder',name:'Folder',version:'1.0.0',publisher:null};
  for (const folder_files of [false, true]) {
    await load({kind:'manage',asked_by:{local:'desk',name:'Desk',publisher:null},action:'remove_data',target,users:[],folder_files});
    assert.equal(main.textContent.includes('This also deletes the files in its Watane folder.'), folder_files);
  }
}
