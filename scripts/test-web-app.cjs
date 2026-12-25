// Deterministic browser-controller regressions. No provider, network or DOM package required.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');
const source = fs.readFileSync(path.join(__dirname, '../web/app.js'), 'utf8');

function fixture() {
  const listeners = {};
  const elements = new Map();
  const requests = [];
  const timers = new Map();
  let timerId = 0;
  const context = {
    console, window: { isSecureContext: true, location: { hostname: 'botbook.test' }, confirm: () => true, addEventListener(type, fn) { (listeners[`window:${type}`] ||= []).push(fn); } }, TextDecoder, AbortController, setTimeout(fn, delay) { timers.set(++timerId, { fn, delay }); return timerId; }, clearTimeout(id) { timers.delete(id); },
    setInterval: () => 1, clearInterval() {},
    document: {
      addEventListener(type, fn) { (listeners[type] ||= []).push(fn); },
      getElementById(id) { return elements.get(id) || null; },
      documentElement: {},
    },
    localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    fetch: async (url, opts) => {
      requests.push({ url, ...opts, body: opts.body && JSON.parse(opts.body) });
      return { ok: true, headers: { get() { return null; } }, text: async () => '{}' };
    },
  };
  vm.createContext(context);
  vm.runInContext(source.slice(0, source.indexOf('  // Restore persisted session')) + `
    globalThis.test = { serverText, errText, switchLang, savedLang, openProfileModal, openNewDeptModal, openNewMachineModal, viewVaultsCatalog, openNewAgentModal, openNewTaskModal, viewProfiles, viewRooms, viewMainChat, viewChat, T, tr, state, designProblems, designStageSvg, safeCard, authorName, refresh: () => refreshFromApi(), screenBox, nudgeLayer, errorPacket, designModalHtml, designMessage, parseDesign, designDocument, designCardHtml, lettaSectionHtml, lettaLinksModalHtml, lettaReach, pluginSectionHtml, pluginLinksModalHtml, pluginReach, worldLayout, worldLink, worldLayerHtml, zoomWorld, agentAccessHtml, accessOverviewHtml, reusableSession, chatModeHtml, sessionTitle, liveActivityHtml, typingStep, parsePlan, planCardHtml, codingScript, viewCoding, openDesktop, apiFetch, backupModalHtml, backupChoices, getModelChoicesForProfile, rememberProject, openProject, newProject, codingProjects, addTeamGroup, coding, setCodingField, buildMessage, withoutBrief, planModalHtml, applyPlan, accessRulesFrom, renderMarkdown, webAccessHtml, proactivityFormHtml, visibleMessages, agentAccessModalHtml, routeBody, workingAgents, renderLocalModelSpeed, viewMachines, startCliLoginFlow, reconcileChatSession,loadActiveSessionMessages, clearSession, render, startSse, stopSse, createSseParser, loadRoomQuestions, renderRoomQuestions, answerRoomQuestion, computeMetrics, viewOverview, viewUsage, viewWorld, viewAgentDashboard, renderProviderQuotaPills,
      replaceRefresh(fn) { refreshFromApi = fn; },
      replaceRender(fn) { render = fn; }, viewSecurity, refresh: () => refreshFromApi(), openNewDesktopVmModal, renderChatFeedMessages, personName, viewIntegrations, measureStage };
  })();`, context);
  context.test.replaceRender(() => {});
  const state = context.test.state;
  Object.assign(state, { token: 'token', orgId: 'org', agents: [{ id: 'a', name: 'A' }, { id: 'b', name: 'B' }],
    sessions: [{ id: 'sa', agent_id: 'a' }, { id: 'sb', agent_id: 'b' }, { id: 'unbound', agent_id: null }],
    activeSessionId: 'sa', mainChatAgentId: 'a' });
  elements.set('modal-root', {});
  elements.set('toast', { classList: { add() {}, remove() {} } });
  return { context, state, elements, requests, listeners, timers,
    async emit(type, target) { for (const fn of listeners[type] || []) await fn({ target, preventDefault() {} }); }
  };
}

(async () => {
  {
    // Agent and mail text is untrusted: rendering it never loads anything and never makes a link.
    const md = fixture().context.test.renderMarkdown;
    const hostile = '![x](https://evil.test/p.png) [bank](https://evil.test) <img src=https://evil.test/a> <a href=https://evil.test>y</a>';
    for (const text of [hostile, '```\n' + hostile + '\n```', '`' + hostile + '`']) assert.doesNotMatch(md(text), /<(img|a|iframe|video|audio|source|link)\b/i);
    assert.match(md(hostile), /https:\/\/evil\.test/, 'the real address stays visible');
    assert.match(fs.readFileSync(`${__dirname}/../web/index.html`, 'utf8'), /img-src 'self' data:/);
    for (const [link] of source.matchAll(/<a [^>]*target="_blank"[^>]*>/g)) assert.match(link, /rel="noopener noreferrer"/);

    const pages = fixture();
    pages.state.actor = { role: 'owner' };
    assert.doesNotMatch(pages.context.test.webAccessHtml({ id: 'a' }), /data-agent-web-fetch/, 'hidden until the server reports it');
    pages.state.webFetchOn = ['a'];
    assert.match(pages.context.test.webAccessHtml({ id: 'a' }), /data-agent-web-fetch="a" checked/);
    pages.state.vaultsState = { vaults: [{ assigned_agent_ids: ['b'] }] };
    assert.match(pages.context.test.webAccessHtml({ id: 'b' }), /vault/);
    pages.state.webOff = ['a'];
    assert.match(pages.context.test.webAccessHtml({ id: 'a' }), /data-agent-web-fetch="a"  disabled/);
  }

  {
    // Server messages arrive in Slovenian; English mode matches them.
    const { test } = fixture().context;
    assert.equal(test.serverText('Razmišljam...'), 'Razmišljam...');
    test.state.lang = 'en';
    assert.equal(test.serverText('GPU aktiven (AMD · 100% v VRAM)'), 'GPU active (AMD · 100% in VRAM)');
    assert.equal(test.serverText('Visoka zasedenost RAM (>90%) · Visoka obremenitev CPU'), 'High RAM use (>90%) · High CPU load');
    assert.equal(test.serverText('Uporabljam WebSearch...'), 'Using WebSearch...');
    assert.equal(test.serverText('anything else'), 'anything else');
  }

  // Internet access: on by default, off only for listed agents, saved as soon as it is switched.
  const web = fixture();
  web.state.actor = { role: 'admin' };
  assert.match(web.context.test.webAccessHtml({ id: 'a' }), /data-agent-web="a" checked/);
  web.state.webOff = ['a'];
  assert.doesNotMatch(web.context.test.webAccessHtml({ id: 'a' }), / checked/);
  web.state.actor = { role: 'read' };
  assert.equal(web.context.test.webAccessHtml({ id: 'a' }), '');
  const webToggle = { checked: true, getAttribute: () => "a", hasAttribute: () => false };
  webToggle.closest = (selector) => (selector === "[data-agent-web]" ? webToggle : null);
  await web.emit("change", webToggle);
  const put = web.requests.find((r) => r.url.endsWith('/agents/a/effort'));
  assert.deepEqual(JSON.parse(JSON.stringify([put.method, put.body])), ['PUT', { web: true }]);
  assert.equal(web.state.webOff.length, 0);

  // Every key the UI asks for exists in both catalogs, and catalog markup is not escaped into view.
  const { T } = fixture().context.test;
  const askedKeys = [...source.matchAll(/\btr\(\s*"(\w+)"/g), ...source.matchAll(/\? "(\w+O[nf]+)" : "(\w+O[nf]+)"/g)].flatMap((m) => m.slice(1));
  for (const lang of ['sl', 'en']) assert.deepEqual(askedKeys.filter((key) => !(key in T[lang])), [], `${lang} catalog is complete`);
  for (const [key, text] of Object.entries(T.sl)) if (/<(b|code)>/.test(text)) assert.ok(!source.includes(`esc(tr("${key}"`), `${key} renders its markup`);
  assert.doesNotMatch(source, /[a-z-]=tr\(/, 'attributes are interpolated');

  const overview = fixture();
  overview.context.fetch = async () => ({ ok: true, headers: {}, text: async () => JSON.stringify([{ id: 1, task_id: 't', role: 'user', content: 'recent hello' }]) });
  await overview.context.test.loadActiveSessionMessages(false);
  assert.match(overview.context.test.viewOverview(), /recent hello/, 'overview renders loaded messages');

  const limits = fixture();
  limits.state.profiles = [{ id: 'c', name: 'Moj Claude', kind: 'claude_cli', status: 'ready' }, { id: 'x', name: 'Moj Codex', kind: 'codex_cli', status: 'ready' }];
  limits.state.limits = { c: { observed_at: 1, report: { state: 'ok', windows: [{ key: 'five_hour', used_percent: 12, resets_text: '5pm' }, { key: 'seven_day', used_percent: 91 }] } },
    x: { observed_at: 1, report: { state: 'login_required', windows: [] } } };
  const pills = limits.context.test.renderProviderQuotaPills();
  assert.match(pills, /Moj Claude: 5 ur 12 % · Teden 91 %/);
  assert.match(pills, /Moj Codex: Prijava je potrebna/);
  assert.doesNotMatch(pills, /tok/, 'limits are never shown as token counts');
  const usage = limits.context.test.viewUsage();
  assert.match(usage, /91 % porabljeno/);
  assert.match(usage, /data-cli-login="x"/, 'an expired sign-in offers signing in again');

  const desktops = fixture();
  desktops.state.desktopContainers = { enabled: true, docker_reachable: true, containers: [
    { name: 'botbook-desktop-a', state: 'starting', status: 'k3s 0/1 · 1 Insufficient cpu.', url: 'https://0.0.0.0:1' } ] };
  const machines = desktops.context.test.viewMachines();
  assert.match(machines, /nima dovolj prostega procesorja/);
  assert.doesNotMatch(machines, /href=[^>]*>Upravljaj</, 'a desktop which cannot start offers no remote link');

  const vm = (url) => {
    desktops.state.desktopContainers.containers = [
      { name: 'botbook-desktop-a', state: 'running', status: 'k3s 1/1 ready (HTTPS)', url } ];
    return desktops.context.test.viewMachines();
  };
  assert.match(vm('https://0.0.0.0:31000'), /href="https:\/\/[^"]*:31000"[^>]*>Upravljaj/);
  assert.doesNotMatch(vm('https://0.0.0.0:31000'), /data-vm-act="start"/, 'a running desktop has no start button');
  assert.match(vm(null), /data-vm-repair[^>]*>Obnovi povezavo/);
  assert.doesNotMatch(vm(null), /▶ Zaženi/, 'a running desktop without an address is repaired, not started');

  const through = (protocol, web_path) => {
    desktops.context.window.location.protocol = protocol;
    desktops.state.desktopContainers.containers = [{ name: 'botbook-desktop-a', state: 'running', status: 'k3s 1/1', url: 'https://0.0.0.0:31000', web_path }];
    return desktops.context.test.viewMachines();
  };
  assert.match(through('http:', '/desktop/botbook-desktop-a/'), /:31000\/desktop\/botbook-desktop-a\/"[^>]*>Upravljaj/);
  assert.match(through('https:', '/desktop/botbook-desktop-a/'), /data-desktop-open data-vm-name="botbook-desktop-a"/);
  assert.doesNotMatch(through('https:', '/desktop/botbook-desktop-a/'), /31000/, 'a domain visitor is never sent to a direct port');
  assert.match(through('https:', null), /data-vm-act="expose"/);
  desktops.context.window.location.protocol = 'http:';
  const signedIn = (manage, extra) => {
    desktops.state.desktopContainers = { enabled: true, docker_reachable: true, manage, can_restart: true, containers: [
      { name: 'botbook-desktop-a', state: 'running', status: 'k3s 1/1', url: manage ? 'https://0.0.0.0:31000' : null, ...extra } ] };
    return desktops.context.test.viewMachines();
  };
  assert.match(signedIn(true, { has_password: true, username: 'botbook', password: 'a1b2c3' }), /<code>botbook<\/code>[^]*<code>a1b2c3<\/code>/);
  assert.match(signedIn(true, { has_password: false }), /nima gesla[^]*data-vm-act="expose"/);
  const reader = signedIn(false, { has_password: true });
  assert.match(reader, /samo skrbnik/);
  assert.doesNotMatch(reader, /data-vm-act|data-desktop-open|nima omrežnega naslova/, 'a reader gets no desktop controls');

  const ticket = fixture();
  const sent = [];
  ticket.context.fetch = async (url, options) => { sent.push({ url, credentials: options.credentials }); return { ok: true, headers: { get() { return null; } }, text: async () => '' }; };
  ticket.context.window.open = () => ({ location: '', close() {} });
  await ticket.context.test.openDesktop('botbook-desktop-a');
  await ticket.context.test.apiFetch('/v1/orgs/org/tasks');
  assert.match(sent[0].url, /desktop-containers\/botbook-desktop-a\/ticket$/);
  assert.deepEqual(sent.map((s) => s.credentials), ['same-origin', 'omit'], 'only the ticket may receive a cookie');

  const map = fixture();
  Object.assign(map.state, { token: null, departments: [], rooms: [{ id: 'r', name: 'Ideje', kind: 'group', members: ['a', 'b'] }] });
  const before = map.context.test.worldLayout();
  map.state.worldPos['agent:a'] = { dx: 300, dy: 200 };
  const after = map.context.test.worldLayout();
  const bot = (layout, id) => layout.bots.find((b) => b.agent.id === id);
  assert.equal(bot(after, 'a').x - bot(before, 'a').x, 300);
  assert.equal(bot(after, 'b').x, bot(before, 'b').x, 'only the dragged card moves');
  assert.ok(after.org.y + after.org.h >= bot(after, 'a').y + 64, 'the organization grows around its cards');
  assert.ok(after.entries[0].y > after.org.y + after.org.h, 'entry points stay below the organization');
  map.state.worldPos['agent:a'] = { dx: -5000, dy: -5000 };
  assert.ok(bot(map.context.test.worldLayout(), 'a').x >= 24, 'cards cannot leave the canvas');
  assert.match(map.context.test.worldLink({ x: 0, y: 0, w: 10, h: 10 }, { x: 100, y: 0, w: 10, h: 10 }), /^M 10 5 C/);

  const layer = () => map.context.test.worldLayerHtml(map.context.test.worldLayout(), '');
  assert.doesNotMatch(layer(), /class="w-org |w-folder/, 'agents without a department stand on the bare canvas');
  map.state.departments = [{ id: 'd', name: 'Prodaja', agents: ['a'] }];
  assert.equal(layer().match(/class="w-folder"/g).length, 1, 'only a department draws a folder');
  assert.doesNotMatch(layer(), /Brez oddelka/);
  map.state.departments = [{ id: 'empty', name: 'Razvoj', agents: [] }];
  assert.equal(new Set(map.context.test.worldLayout().bots.map((b) => b.x)).size, Math.min(3, map.state.agents.length), 'loose agents do not stack in one column');
  map.state.departments = [];

  assert.match(layer(), /data-nav="vaults" data-drag="vault:none"/, 'without a vault the world offers adding one');
  map.state.departments = [{ id: 'd', name: 'Prodaja', agents: ['b'] }];
  map.state.vaultsState = { vaults: [{ id: 'v', name: 'Wiki', path: '/data/vaults/wiki', access_mode: 'read_only', assigned_agent_ids: ['a'], assigned_department_ids: ['d'] }] };
  assert.match(layer(), /data-world-node="vault:v"/);
  assert.equal(layer().match(/class="w-line vault/g).length, 2, 'a vault links to its agents and departments');
  assert.match(layer(), /2 z dostopom · samo branje/);
  const placed2 = map.context.test.worldLayout();
  assert.ok(placed2.vaults[0].y > placed2.org.y + placed2.org.h && placed2.entries[0].y > placed2.vaults[0].y + 64, 'vaults sit between agents and entry points');
  map.state.vaultsState = { vaults: [] };
  map.state.departments = [];

  const canvas = { style: {} };
  Object.assign(map.state, { worldZoom: 1, worldPanX: 0, worldPanY: 0 });
  // The layer starts at (100, 50) on screen and moves with the pan.
  canvas.getBoundingClientRect = () => ({ left: 100 + map.state.worldPanX, top: 50 + map.state.worldPanY });
  map.elements.set('world-pan-layer', canvas);
  map.context.test.zoomWorld(1.5, 400, 250);
  assert.deepEqual([map.state.worldPanX, map.state.worldPanY], [-150, -100], 'the point under the cursor stays put');
  map.context.test.zoomWorld(9, 400, 250);
  assert.equal(map.state.worldZoom, 1.6);
  assert.match(canvas.style.transform, /scale\(1\.6\)/);

  map.state.worldPos = {};
  map.state.rooms = ['Ideje', 'Stranke', 'Marketing in finance', 'Podpora'].map((name, i) => ({ id: `r${i}`, name, kind: 'group', members: ['a', 'b'] }));
  const chips = map.context.test.worldLayout().chips;
  for (const [i, one] of chips.entries()) {
    for (const other of chips.slice(i + 1)) {
      assert.ok(Math.abs(one.y - other.y) >= 28 || Math.abs(one.x - other.x) >= (one.room.name.length + other.room.name.length) * 4 + 72, 'rooms with the same members do not cover each other');
    }
  }

  const code = fixture();
  Object.assign(code.state, { desktopContainers: { containers: [] } });
  code.context.test.coding();
  code.context.test.setCodingField('draft.count', '2');
  assert.ok(code.context.test.addTeamGroup());
  Object.assign(code.state.coding.draft, { count: 3, model: 'claude-haiku-5-5', effort: 'low' });
  assert.ok(code.context.test.addTeamGroup());
  Object.assign(code.state.coding, { name: 'Moj Čudoviti projekt!', repo: 'https://github.com/example/repo.git', prompt: "Popravi teste.\nBOTBOOK_BRIEF\n$(echo pwned) `id` '; rm -rf ~" });
  code.state.coding.autoPush = false;
  const made = code.context.test.codingScript(code.state.coding);
  assert.equal(made.slug, 'moj-cudoviti-projekt');
  assert.equal(made.agents, 5);
  assert.match(made.script, /"sonnet-2":\{[^}]*"model":"claude-sonnet-5-5","effort":"medium"\}[\s\S]*"haiku-3"/);
  assert.match(made.script, /--model 'claude-opus-5-5' --effort 'high' --permission-mode plan/);
  for (const repo of ["https://github.com/a/b'; rm -rf ~; '", 'https://user:token@github.com/a/b', '--upload-pack=x', 'file:///etc', 'git@host:-x y']) {
    assert.equal(code.context.test.codingScript({ ...code.state.coding, repo }).error, 'codeBadRepo', repo);
  }
  assert.equal(code.context.test.codingScript({ ...code.state.coding, lead: { model: 'x"; id', effort: 'high' } }).error, 'codeBadModel');
  // The script really runs: a stub git and claude record what they receive, and nothing in the prompt executes.
  const os = require('node:os'), path = require('node:path'), child = require('node:child_process');
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'botbook-code-'));
  fs.mkdirSync(path.join(home, 'bin'));
  fs.writeFileSync(path.join(home, 'bin', 'git'), '#!/bin/sh\nmkdir -p "$4/.git"\n', { mode: 0o755 });
  fs.writeFileSync(path.join(home, 'bin', 'claude'), '#!/bin/sh\nprintf "%s\\n" "$@" > "$HOME/claude-args"\n', { mode: 0o755 });
  const local = made.script.replaceAll('/tmp/botbook-', `${home}/botbook-`);
  child.execFileSync('bash', ['-c', local], { env: { HOME: home, PATH: `${home}/bin:/usr/bin:/bin` } });
  const args = fs.readFileSync(path.join(home, 'claude-args'), 'utf8');
  assert.match(args, /\$\(echo pwned\) `id` '; rm -rf ~/, 'the prompt reaches Claude as text');
  assert.ok(!args.includes('\npwned\n') && fs.existsSync(home));
  fs.rmSync(home, { recursive: true, force: true });
  assert.match(code.context.test.viewCoding(), /2× Sonnet 5\.5[\s\S]*3× Haiku 5\.5/);

  // Own branches and regular pushing, run for real against a local remote.
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'botbook-push-'));
  const env = { HOME: work, PATH: `${work}/bin:/usr/bin:/bin`, BOTBOOK_RETRY_WAIT: '0', GIT_CONFIG_NOSYSTEM: '1' };
  const sh = (command) => child.execFileSync('bash', ['-c', command], { env, cwd: work, encoding: 'utf8' });
  sh('git init -q --bare origin.git && git clone -q origin.git seed 2>/dev/null && cd seed && echo a > a && git add a && git -c user.email=t@t -c user.name=t commit -qm a && git push -q origin HEAD');
  fs.mkdirSync(path.join(work, 'bin'));
  // The stub claude does a worker's change, leaves a secret file, then runs the Stop hook it was given.
  fs.writeFileSync(path.join(work, 'bin', 'claude'), `#!/bin/bash
printf "%s\\n" "$@" > "$HOME/claude-args"
echo b > ../work/sonnet-1/b; echo SECRET=1 > ../work/sonnet-1/.env
hook=$(sed 's/.*"Stop":\\[{"hooks":\\[{"type":"command","command":"//; s/","timeout".*//; s/\\\\"/"/g' ../settings.json)
eval "$hook" > "$HOME/hook-out"
`, { mode: 0o755 });
  Object.assign(code.state.coding, { name: 'Veje', prompt: 'naloga', ownBranches: true, autoPush: true, team: [{ count: 1, model: 'claude-sonnet-5-5', effort: 'low', role: '' }] });
  const branched = code.context.test.codingScript(code.state.coding).script.replaceAll('/tmp/botbook-', `${work}/botbook-`).replace('https://github.com/example/repo.git', `${work}/origin.git`);
  sh(branched);
  assert.match(fs.readFileSync(path.join(work, 'claude-args'), 'utf8'), /--settings\n\.\.\/settings\.json\n--add-dir\n/);
  assert.equal(sh('git -C origin.git for-each-ref --format="%(refname:short)" refs/heads/botbook').trim(), 'botbook/veje/lead\nbotbook/veje/sonnet-1');
  assert.equal(sh('git -C origin.git ls-tree --name-only botbook/veje/sonnet-1').trim(), 'a\nb', 'work is pushed, the secret file is not');
  assert.equal(fs.readFileSync(path.join(work, 'hook-out'), 'utf8'), '');
  // GitHub gone: the save hook stops Claude, the check hook keeps it stopped, and a new run refuses to start.
  sh('mv origin.git away.git');
  const saver = 'bash "$HOME/botbook-projects/veje/save.sh"';
  const stopped = JSON.parse(sh(saver));
  assert.equal(stopped.continue, false);
  assert.equal(stopped.hookSpecificOutput.permissionDecision, 'deny');
  assert.equal(JSON.parse(sh(`${saver} --check`)).continue, false);
  fs.rmSync(path.join(work, 'claude-args'));
  assert.throws(() => sh(branched), /Stopping/);
  assert.ok(!fs.existsSync(path.join(work, 'claude-args')));
  sh('mv away.git origin.git');
  assert.equal(sh(saver), '');
  assert.equal(sh(`${saver} --check`), '');
  fs.rmSync(work, { recursive: true, force: true });

  const art = fixture();
  const scene = { title: '<img src=x onerror=1>', duration: 4, layers: [
    { type: 'box', x: 480, y: 270, w: 100, h: 50, fill: 'url(https://evil)', keys: [{ t: 2, x: 600, ease: 'out' }, { t: 1, opacity: 0 }] },
    { type: 'text', x: 1, y: 2, text: '</text><script>alert(1)</script>', fill: '#fff' }] };
  const parsed = art.context.test.parseDesign(`ok\n\`\`\`botbook-design\n${JSON.stringify(scene)}\n\`\`\``);
  const doc = art.context.test.designDocument(parsed);
  assert.doesNotMatch(doc, /<script|<img|evil/);
  assert.match(doc, /@keyframes bbd-k0\{0%\{[^}]*opacity:1;animation-timing-function[^}]*\}25%\{[^}]*opacity:0;animation-timing-function:cubic-bezier\(\.16,1,\.3,1\)\}50%\{transform:translate\(600px,270px\)/);
  assert.match(art.context.test.designDocument(parsed, 1.5), /animation-delay:-1\.5s!important/);
  assert.ok(art.context.test.parseDesign('```botbook-design\n{"layers":[{"type":"path","d":"M0 0\\" onload=\\"x"}]}\n```').errors);
  assert.ok(art.context.test.parseDesign('```botbook-design\nnot json\n```').errors);
  assert.equal(art.context.test.parseDesign('no block'), null);
  assert.match(art.context.test.designCardHtml({ taskId: 't', text: `\`\`\`botbook-design\n${JSON.stringify(scene)}\n\`\`\`` }), /data-design-open="t"/);
  assert.ok(art.context.test.designMessage('x').includes('[[botbook-design]]'));
  // Screens, manual offsets and the problems found in measured frames.
  assert.match(doc, /@media \(max-width:600px\)\{\.bbd-p0/);
  assert.deepEqual([...art.context.test.screenBox(parsed, { w: 480, h: 960 })], [0, -690, 960, 1920]);
  const view = { taskId: 't', scene: parsed, screen: 'phone', layer: 0, problems: [{ kind: 'off', layer: 0, t: 4, screen: 'phone' }] };
  art.context.test.nudgeLayer(view, 0, 30, -5, 1.5);
  assert.match(art.context.test.designStageSvg(parsed, 'phone'), /\.bbd-p0\{transform:translate\(30px,-5px\)\}\.bbd-s0\{transform:scale\(1\.5\)\}/);
  assert.match(art.context.test.designStageSvg(parsed, 'desktop'), /\.bbd-p0\{transform:translate\(0px,0px\)\}/);
  const packet = art.context.test.errorPacket(view);
  assert.match(packet, /"place":\{"phone":\{"dx":30,"dy":-5,"scale":1\.5\}\}/);
  assert.ok(art.context.test.parseDesign(packet.replace('```json', '```botbook-design')).layers[0].place.phone);
  assert.match(art.context.test.designModalHtml('t', parsed), /data-design-screen="phoneSmall"[\s\S]*design-fps[\s\S]*data-design-send/);
  const screen = { id: 'phone', w: 390, h: 844 };
  const item = (x, y, more) => ({ type: 'box', x, y, w: 50, h: 20, opacity: 1, painted: true, fontPx: 0, ...more });
  const kinds = (samples, loop) => Array.from(art.context.test.designProblems(samples, screen, loop)).map((p) => `${p.kind}:${p.layer}`).sort();
  assert.deepEqual(kinds([{ t: 0, boxes: [item(-100, 10)] }, { t: 1, boxes: [item(10, 10)] }], false), [], 'entering from outside is fine');
  assert.deepEqual(kinds([{ t: 0, boxes: [item(10, 10)] }, { t: 0.03, boxes: [item(10, 600)] }], true), ['jump:0', 'seam:0']);
  assert.deepEqual(kinds([{ t: 0, boxes: [item(370, 10)] }, { t: 1, boxes: [item(370, 10)] }], false), ['off:0']);
  const text = item(10, 10, { type: 'text', fontPx: 8 });
  assert.deepEqual(kinds([{ t: 0, boxes: [item(0, 0), text, item(30, 10)] }], false), ['covered:1', 'small:1']);

  const shelf = fixture();
  const store = {};
  shelf.context.localStorage.getItem = (key) => store[key] ?? null;
  shelf.context.localStorage.setItem = (key, value) => { store[key] = value; };
  Object.assign(shelf.state, { desktopContainers: { containers: [] } });
  for (const name of ['Prvi', 'Drugi']) {
    Object.assign(shelf.context.test.coding(), { name, repo: 'https://github.com/a/b.git', prompt: `naloga ${name}`, team: [{ count: 2, model: 'claude-sonnet-5-5', effort: 'low', role: '' }] });
    shelf.context.test.rememberProject();
  }
  shelf.context.test.newProject();
  assert.equal(shelf.state.coding.name, '');
  assert.match(shelf.context.test.viewCoding(), /Projekti[\s\S]*Drugi[\s\S]*Prvi[\s\S]*2× Sonnet 5\.5/);
  assert.ok(shelf.context.test.openProject('prvi'));
  assert.equal(shelf.state.coding.prompt, 'naloga Prvi');
  const again = shelf.context.test.codingScript({ ...shelf.state.coding, prompt: '' }, 'continue');
  assert.match(again.script, /claude --continue --model 'claude-opus-5-5'/);
  assert.doesNotMatch(again.script, /git clone|permission-mode/);
  assert.match(shelf.context.test.codingScript(shelf.state.coding, 'resume').script, /claude --resume /);

  const spare = fixture();
  spare.state.profiles = [{ id: 'p', name: 'Claude', kind: 'claude_cli' }, { id: 'x', name: 'Koda', kind: 'codex_cli' }, { id: 'g', name: 'Google', kind: 'antigravity_cli' }, { id: 'l', name: 'Lokalni', kind: 'openai_endpoint' }];
  spare.state.agents = [{ id: 'a', name: 'Pisec', profileId: 'p' }];
  spare.state.fallbackEditor = { agentId: 'a', primary: 'p', revision: 0, queue: [{ profile_id: 'x' }], models: { x: 'gpt-5.2', g: 'gemini-2.5-pro' }, adding: 'g', paid: false };
  const dialog = spare.context.test.backupModalHtml();
  assert.match(dialog, /id="bk-0-model-sel"[\s\S]*value="gpt-5\.2" selected[\s\S]*id="bk-add-profile"[\s\S]*value="g" selected[\s\S]*gemini-2\.5-flash/);
  assert.deepEqual({ ...spare.context.test.backupChoices(spare.state.fallbackEditor) }, { x: 'gpt-5.2' }, 'only queued profiles keep a model');
  assert.ok(spare.context.test.getModelChoicesForProfile(spare.state.profiles[0]).some((c) => c.value === 'claude-haiku-5-5'));

  const letta = fixture();
  Object.assign(letta.state, { agents: [{ id: 'a', name: 'Pisec' }, { id: 'b', name: 'Bralec' }], departments: [{ id: 'd', name: 'Ekipa', agents: ['b'] }] });
  assert.equal(letta.context.test.lettaSectionHtml(), '', 'hidden until an administrator has loaded it');
  letta.state.letta = { servers: [{ id: 's', name: 'Spomin', base_url: 'https://letta.example.com', has_key: true, created_at: 1 }], links: [{ server_id: 's', subject: 'agent', subject_id: 'a', access: 'read' }, { server_id: 's', subject: 'department', subject_id: 'd', access: 'read_write' }] };
  const lettaHtml = letta.context.test.lettaSectionHtml();
  assert.match(lettaHtml, /Spomin[\s\S]*letta\.example\.com[\s\S]*Pisec · branje[\s\S]*Ekipa · branje in pisanje[\s\S]*2 agentov z dostopom/);
  assert.ok(!/api_key|password/.test(lettaHtml.replace(/id="lt-key"[^>]*>/, '')), 'a stored key is never shown');
  assert.equal(letta.context.test.lettaReach('s').get('b'), 'read_write');
  assert.match(letta.context.test.lettaLinksModalHtml(letta.state.letta.servers[0]), /data-letta-subject="a"[\s\S]*value="read" selected[\s\S]*data-letta-kind="department"[\s\S]*value="read_write" selected/);

  const plugins = fixture();
  Object.assign(plugins.state, { agents: [{ id: 'a', name: 'Pisec' }, { id: 'b', name: 'Bralec' }], departments: [{ id: 'd', name: 'Ekipa', agents: ['b'] }] });
  assert.equal(plugins.context.test.pluginSectionHtml(), '', 'hidden until an administrator has loaded it');
  plugins.state.plugins = { plugins: [{ id: 'p', name: 'Dokumenti', provider: 'claude_code', source: 'docs@trznica', note: '', enabled: false, created_at: 1 }], links: [{ plugin_id: 'p', subject: 'agent', subject_id: 'a' }, { plugin_id: 'p', subject: 'department', subject_id: 'd' }] };
  assert.match(plugins.context.test.pluginSectionHtml(), /Dokumenti[\s\S]*Claude Code[\s\S]*izklopljen[\s\S]*docs@trznica[\s\S]*Pisec[\s\S]*Ekipa[\s\S]*2 agentov ga dobi/);
  assert.equal(plugins.context.test.pluginReach('p').size, 2);
  assert.match(plugins.context.test.pluginLinksModalHtml(plugins.state.plugins.plugins[0]), /data-plugin-subject="a" checked[\s\S]*data-plugin-kind="department" data-plugin-subject="d" checked/);

  const build = fixture();
  Object.assign(build.state, { actor: { role: 'owner' }, profiles: [{ id: 'p', name: 'Claude', kind: 'claude_cli' }], agents: [{ id: 'a', name: 'Pisec' }], departments: [], catalogItems: [], vaultsState: { vaults: [] } });
  const plan = (body) => '```botbook-plan\n' + JSON.stringify(body) + '\n```';
  const good = build.context.test.parsePlan(plan({ departments: [{ name: 'Prodaja' }], agents: [{ name: 'Raziskovalec', profile: 'claude', department: 'prodaja', effort: 'ultra' }] }));
  assert.equal(good.agents[0].effort, 'medium');
  assert.equal(build.context.test.parsePlan('brez načrta'), null);
  assert.match(build.context.test.parsePlan(plan({ agents: [{ name: 'X', profile: 'Tuji' }] })).errors.join(), /profile "Tuji"/);
  assert.ok(build.context.test.parsePlan(plan({ agents: [{ name: 'Pisec', profile: 'Claude' }] })).errors, 'an existing agent is never overwritten');
  assert.ok(build.context.test.parsePlan(plan({ delete_agents: ['Nihče'] })).errors);
  const asked = build.context.test.buildMessage('naredi ekipo');
  assert.equal(build.context.test.withoutBrief(asked), 'naredi ekipo');
  const answer = { role: 'assistant', taskId: 't', text: plan({ delete_agents: ['Pisec'] }) };
  build.state.chatMessages = [{ role: 'user', taskId: 't', text: 'navadno sporočilo' }, answer];
  assert.equal(build.context.test.planCardHtml(answer), '', 'only a builder request offers a plan');
  build.state.chatMessages[0].text = asked;
  assert.equal(build.context.test.planCardHtml(answer), '', 'a mark in the text, which any sender can write, never offers Apply');
  build.state.chatMessages[0].setupBuilder = true;
  assert.match(build.context.test.planCardHtml(answer), /Odstrani agenta[\s\S]*data-plan-apply="t"/);
  build.state.actor = { role: 'member' };
  build.context.localStorage.getItem = () => '["t"]';
  build.state.agents = [];
  assert.match(build.context.test.planCardHtml(answer), /Načrt je izveden/, 'an applied plan stays applied although it no longer validates');
  build.context.localStorage.getItem = () => null;
  build.state.agents = [{ id: 'a', name: 'Pisec' }];
  assert.doesNotMatch(build.context.test.planCardHtml(answer), /data-plan-apply/);
  const few = { delete_agents: ['a', 'b', 'c'], delete_departments: [], departments: [], new_skills: [], new_vaults: [], agents: [] };
  assert.doesNotMatch(build.context.test.planModalHtml('t', few), /name="word"/);
  assert.match(build.context.test.planModalHtml('t', { ...few, delete_departments: ['d'] }), /name="word"[^>]*pattern="IZBRIŠI"/);
  build.requests.length = 0;
  build.context.fetch = async (url, options) => { build.requests.push({ url, method: options.method, body: options.body }); const data = url.endsWith('/agents') ? { id: 'new' } : url.endsWith('/route') ? { revision: 0 } : url.endsWith('/departments') ? [{ id: 'd', name: 'Prodaja', members: [], revision: 2 }] : {}; return { ok: true, headers: { get() { return null; } }, text: async () => JSON.stringify(data) }; };
  const steps = [];
  await build.context.test.applyPlan(good, (label, ok) => steps.push(ok));
  assert.deepEqual([...steps], [true, true]);
  assert.deepEqual(build.requests.filter((r) => r.method !== 'GET' && r.method).map((r) => r.url.replace(/^\/v1\/orgs\/[^/]+/, '')), ['/departments', '/agents', '/agents/new/effort', '/departments/d/members']);

  const live = fixture();
  live.state.noAnim = true;
  const box = live.context.test.liveActivityHtml({ task_id: 't', answer: '<b>zdravo', thinking: 'premislek', steps: ['Razmišljam...', 'Read: a.txt'], tools: [], files: [] });
  assert.match(box, /Potek dela[\s\S]*Read: a\.txt[\s\S]*premislek[\s\S]*id="live-answer"[^>]*>&lt;b&gt;zdravo</);
  live.state.noAnim = false;
  assert.match(live.context.test.liveActivityHtml({ task_id: 'u', answer: 'abc' }), /id="live-answer"[^>]*><\/div>/, 'a new answer starts empty and is typed');
  assert.equal(live.context.test.typingStep(0, 480), 20);
  assert.equal(live.context.test.typingStep(479, 480), 480);

  const talk = fixture();
  Object.assign(talk.state, { sessions: [{ id: 's1', agent_id: 'a', number: 4, title: 'staro' }], activeSessionId: 's1', messagesSessionId: 's1', chatMessages: [{ role: 'user' }], continueSession: null });
  assert.equal(talk.context.test.reusableSession('a'), null, 'a message starts a new session by default');
  assert.match(talk.context.test.chatModeHtml('a'), /data-chat-mode="new" aria-pressed="true"/);
  talk.state.continueSession = 's1';
  assert.equal(talk.context.test.reusableSession('a').id, 's1');
  assert.equal(talk.context.test.reusableSession('b'), null);
  Object.assign(talk.state, { continueSession: null, chatMessages: [] });
  assert.equal(talk.context.test.reusableSession('a').id, 's1', 'an empty session is filled, not duplicated');
  assert.equal(talk.context.test.sessionTitle('a\n  b ' + 'x'.repeat(80)).length, 60);
  assert.equal(talk.context.test.sessionTitle('x'.repeat(58) + '\u{1F600}' + 'y'.repeat(9)), 'x'.repeat(58) + '\u{1F600}…', 'an emoji at the cut stays whole');

  const rights = fixture();
  Object.assign(rights.state, { agents: [{ id: 'a', name: 'Pisec' }], profiles: [{ id: 'p', name: 'Claude', kind: 'claude_cli' }, { id: 'l', name: 'Lokalni', kind: 'openai_endpoint' }] });
  rights.state.access = { users: [], accounts: [{ agent_id: 'a', profile_id: 'p', allowed: true, weekly_tokens: 100, max_account_percent: 70, used_tokens: 150, account_percent: 20, percent_observed_at: 1, blocked: 'token_limit' }] };
  assert.match(rights.context.test.agentAccessHtml('a'), /meja žetonov dosežena[\s\S]*150 \/ 100 žetonov[\s\S]*20 % \/ 70 %/);
  assert.match(rights.context.test.accessOverviewHtml(), /Pisec · Claude[\s\S]*class="full" style="width:100%"/);
  const modal = rights.context.test.agentAccessModalHtml('a');
  assert.equal(modal.match(/name="percent"[^>]*disabled/g).length, 1, 'only an account which reports percent takes a percent limit');
  assert.deepEqual(JSON.parse(JSON.stringify(rights.context.test.accessRulesFrom([{ profile: 'p', allowed: true, tokens: '500', percent: '' }, { profile: 'l', allowed: false, tokens: '9', percent: '' }]))), [
    { profile_id: 'p', allowed: true, weekly_tokens: 500, max_account_percent: null },
    { profile_id: 'l', allowed: false, weekly_tokens: null, max_account_percent: null }]);
  rights.state.access = null;
  assert.equal(rights.context.test.agentAccessHtml('a'), '', 'people who may not read rules see no panel');

  const queue = fixture();
  const link = (profile_id) => ({ profile_id, mode: 'auto', api_key_opt_in: null, hours: null, usage: null });
  const body = queue.context.test.routeBody('p1', [link('p3'), link('p1'), link('p2')], false, 4);
  assert.deepEqual([...body.links.map((l) => l.profile_id)], ['p1', 'p3', 'p2'], 'the primary stays first and only once');
  assert.equal(body.revision, 4);
  assert.equal(queue.context.test.routeBody('p1', [], true, 0).links.length, 0, 'no backups means no route');
  queue.state.chatThinking = null;
  assert.deepEqual([...queue.context.test.workingAgents([{ agentId: 'b', state: 'queued' }, { agentId: 'a', state: 'running' }])], ['a', 'b']);
  queue.state.profiles = [{ id: 'l', name: 'Lokalni', kind: 'openai_endpoint' }];
  queue.state.attempts = [{ profile_id: 'l', started_at: 10, finished_at: 20, tokens: { input: 5, output: 40 } }];
  assert.match(queue.context.test.renderLocalModelSpeed(), /4\.0 tok\/s/);

  const signIn = fixture();
  const signInBox = {};
  signIn.elements.set('cli-login-body', signInBox);
  let connection = { id: 'conn', state: 'waiting', auth_url: 'https://claude.com/a', user_code: null };
  signIn.context.fetch = async () => ({ ok: true, headers: { get() { return null; } }, text: async () => JSON.stringify(connection) });
  const pollSignIn = async () => {
    const [id, timer] = [...signIn.timers].find(([, t]) => t.delay === 1200 || t.delay === 1500);
    signIn.timers.delete(id);
    await timer.fn();
  };
  await signIn.context.test.startCliLoginFlow('c');
  assert.match(signInBox.innerHTML, /id="cli-auth-code"/);
  signInBox.innerHTML = 'code being pasted';
  const progress = {};
  signIn.elements.set('cli-login-progress', progress);
  await pollSignIn();
  assert.match(progress.textContent, /čakam na prijavo · 0 s/, 'waiting shows what is happening and for how long');
  connection = { ...connection, state: 'exchanging', auth_url: null };
  await pollSignIn();
  assert.match(progress.textContent, /Preverjam prijavo/);
  assert.equal(signInBox.innerHTML, 'code being pasted', 'polling must not redraw the sign-in form');
  connection = { ...connection, state: 'completed', auth_url: null };
  await pollSignIn();
  assert.match(signInBox.innerHTML, /Uspešno prijavljeno/);

  // A sign-in which was replaced while its request was in flight neither draws nor polls.
  const twoLogins = fixture();
  const twoBox = { innerHTML: '' };
  twoLogins.elements.set('cli-login-body', twoBox);
  Object.assign(twoLogins.state, { profiles: [{ id: 'one', name: 'Prvi', kind: 'claude_cli' }, { id: 'two', name: 'Drugi', kind: 'claude_cli' }] });
  const held = [];
  twoLogins.context.fetch = (url) => new Promise((resolve) => held.push({ url, answer: (body) => resolve({ ok: true, headers: { get() { return null; } }, text: async () => JSON.stringify(body) }) }));
  const loginOne = twoLogins.context.test.startCliLoginFlow('one');
  const loginTwo = twoLogins.context.test.startCliLoginFlow('two');
  held[1].answer({ id: 'conn-two', state: 'waiting', auth_url: 'https://claude.com/two' });
  await loginTwo;
  held[0].answer({ id: 'conn-one', state: 'waiting', auth_url: 'https://claude.com/one' });
  await loginOne;
  assert.match(twoBox.innerHTML, /data-profile-id="two" data-conn-id="conn-two"/, 'the newer sign-in keeps its dialog');
  assert.equal([...twoLogins.timers.values()].filter((t) => t.delay === 1200).length, 1, 'only the newer sign-in polls');

  // The dashboard editor never shows or saves one agent's code under another agent.
  const editor = fixture();
  const docs = [];
  editor.context.fetch = (url) => new Promise((resolve) => docs.push({ url, answer: (body) => resolve({ ok: true, headers: { get() { return null; } }, text: async () => JSON.stringify(body) }) }));
  const settle = () => new Promise((resolve) => setImmediate(resolve));
  const editorOf = (id) => { editor.state.dashboardAgentId = id; return editor.context.test.viewAgentDashboard(); };
  assert.match(editorOf('a'), /type="submit" disabled/, 'nothing can be saved before the document arrived');
  docs[0].answer({ title: 'Title of A', enabled: true, code: 'code of A' });
  await settle();
  assert.match(editorOf('a'), /code of A[^]*type="submit" >/);
  const other = editorOf('b');
  assert.doesNotMatch(other, /code of A|Title of A/);
  assert.match(other, /type="submit" disabled/);
  editorOf('a'); editorOf('b');
  docs[3].answer({ title: 'Title of B', enabled: true, code: 'code of B' });
  docs[2].answer({ title: 'Title of A', enabled: true, code: 'code of A' });
  await settle();
  assert.match(editorOf('b'), /code of B/, 'a late answer for another agent is ignored');
  editor.elements.set('dash-title', { value: 't' }); editor.elements.set('dash-code', { value: 'c' });
  const sentBefore = docs.length;
  await editor.emit('submit', { id: 'agent-dash-form', getAttribute: () => 'a' });
  assert.equal(docs.length, sentBefore, 'a form for an agent without a loaded document sends nothing');

  // A Claude subscription is only opted in when its box was ticked.
  for (const ticked of [false, true]) {
    const consent = fixture();
    consent.context.test.replaceRefresh(async () => {});
    consent.state.profiles = [];
    consent.context.fetch = async (url, opts) => { consent.requests.push({ url, body: opts.body && JSON.parse(opts.body) }); return { ok: true, headers: { get() { return null; } }, text: async () => '{"id":"p"}' }; };
    for (const [id, value] of [['pf-name', 'Moj'], ['pf-kind', 'claude_cli'], ['pf-origin', ''], ['pf-model', '']]) consent.elements.set(id, { value });
    consent.elements.set('pf-consent', { checked: ticked });
    await consent.emit('submit', { id: 'profile-form', querySelector: () => null });
    const created = consent.requests.find((r) => r.url.endsWith('/profiles'));
    assert.equal(created.body.subscription_opt_in, ticked);
    assert.equal(consent.requests.some((r) => r.url.endsWith('/connections')), ticked, 'sign-in only starts after consent');
  }

  // A failed or rate limited read keeps what was there; only 403 and 404 mean nothing.
  const flaky = fixture();
  let flakyReply = { ok: true, status: 200, body: '[{"task_id":"t","role":"user","content":"kept"}]' };
  const sentFlaky = [];
  flaky.context.fetch = async (url, opts) => {
    sentFlaky.push(`${opts.method} ${url}`);
    const reply = url.endsWith('/messages') ? flakyReply : url.endsWith('/profiles') ? { ok: false, status: 429, body: '' } : { ok: true, status: 200, body: '{}' };
    return { ok: reply.ok, status: reply.status, headers: { get() { return null; } }, text: async () => reply.body };
  };
  await flaky.context.test.loadActiveSessionMessages(false);
  flakyReply = { ok: false, status: 429, body: '' };
  await flaky.context.test.loadActiveSessionMessages(false);
  assert.equal(flaky.state.chatMessages[0].text, 'kept');
  flakyReply = { ok: false, status: 403, body: '' };
  await flaky.context.test.loadActiveSessionMessages(false);
  assert.equal(flaky.state.chatMessages.length, 0);
  await flaky.context.test.refresh();
  sentFlaky.length = 0;
  await flaky.emit('submit', { id: 'agent-access-form', getAttribute: () => 'a', querySelectorAll: () => [] });
  assert.deepEqual(sentFlaky.filter((r) => !r.startsWith('GET')), [], 'no rules are written from a list which never loaded');

  // Moving an agent keeps its backup queue when a later step fails, and changes nothing when the queue cannot be read.
  for (const routeReadable of [true, false]) {
    const move = fixture();
    move.context.test.replaceRefresh(async () => {});
    move.state.agents = [{ id: 'a', name: 'A', profileId: 'p1', description: '' }];
    for (const [id, value] of [['rebind-desc', 'new'], ['rebind-profile', 'p2']]) move.elements.set(id, { value });
    const writes = [];
    move.context.fetch = async (url, opts) => {
      if (opts.method !== 'GET') writes.push(`${opts.method} ${url.split('/').pop()}`);
      const ok = !url.endsWith('/description') && (routeReadable || !url.endsWith('/route'));
      return { ok, status: ok ? 200 : 409, headers: { get() { return null; } }, text: async () => JSON.stringify(url.endsWith('/route') ? { links: [{ profile_id: 'p1' }, { profile_id: 'p3', model: 'm' }], policy: {}, revision: 1 } : {}) };
    };
    await move.emit('submit', { id: 'rebind-form', getAttribute: (name) => (name === 'data-agent-id' ? 'a' : '0'), querySelector: () => null });
    assert.deepEqual(writes, routeReadable ? ['POST profile', 'PUT effort', 'PUT description', 'PUT route'] : []);
  }

  // Enabling TOTP issues a new token, and live updates continue under it.
  const totp = fixture();
  totp.context.test.replaceRefresh(async () => {});
  for (const [id, value] of [['totp-confirm-pass', 'pw'], ['totp-confirm-code', '123456']]) totp.elements.set(id, { value });
  const streams = [];
  totp.context.fetch = async (url, opts) => {
    if (url.endsWith('/dashboard/events')) { streams.push(opts.headers.Authorization); return new Promise(() => {}); }
    return { ok: true, headers: { get() { return null; } }, text: async () => '{"authentication":{"token":"renewed"}}' };
  };
  await totp.emit('click', { closest(selector) { return selector === '#btn-totp-confirm' ? this : null; } });
  assert.deepEqual(streams, ['Bearer renewed']);

  // Isolation is only claimed when the server reports a sandbox.
  const isolation = fixture();
  Object.assign(isolation.state, { token: null, departments: [], rooms: [] });
  for (const [caps, expected] of [[null, /Stanje peskovnika neznano/], [{ sandbox_available: false, unavailable_reason: 'sandbox_unavailable', max_agents: 4 }, /Peskovnik ni na voljo[^]*sandbox_unavailable/], [{ sandbox_available: true, max_agents: 4 }, /Peskovnik na voljo/]]) {
    isolation.state.runtimeCaps = caps;
    const shown = isolation.context.test.viewMachines();
    assert.match(shown, expected);
    assert.doesNotMatch(shown, /k3s_pod_isolation|k3s Pod sandbox/);
    if (!caps || !caps.sandbox_available) assert.doesNotMatch(shown, /Landlock/);
  }

  // Unsaved ticks and the project search survive a background redraw: it only keeps fields which have an id.
  const kept = fixture();
  Object.assign(kept.state, { token: null, departments: [{ id: 'd', name: 'Razvoj', agents: ['a'] }], rooms: [], selectedWorldNode: 'dept:d',
    vaultsState: { vaults: [{ id: 'v', name: 'Wiki', path: '/data/v', access_mode: 'read_only', assigned_agent_ids: [], assigned_department_ids: [] }] },
    catalogItems: [{ id: 'k', name: 'Skill', kind: 'skill', assigned_agent_ids: [], assigned_department_ids: [] }] });
  for (const agent of kept.state.agents) Object.assign(agent, { model: 'm', status: 'ready', color: '#000' });
  const members = kept.context.test.viewWorld();
  kept.state.selectedWorldNode = 'agent:a';
  const resources = kept.context.test.viewWorld();
  kept.context.localStorage.getItem = (key) => (key.startsWith('botbook.codingProjects') ? JSON.stringify([{ slug: 's', name: 'S', repo: 'r', team: [], lead: { model: '' } }]) : null);
  const projects = kept.context.test.viewCoding();
  for (const [html, marker] of [[members, 'name="dept_agent"'], [resources, 'name="ed-vaults"'], [resources, 'name="ed-catalog"'], [projects, 'data-code-search']]) {
    const fields = (html.match(/<input[^>]*>/g) || []).filter((tag) => tag.includes(marker));
    assert.ok(fields.length && fields.every((tag) => / id="/.test(tag)), `${marker} keeps its value across redraws`);
  }

  // Removing and revoking ask first; a refusal sends nothing.
  for (const attribute of ['data-vm-act', 'data-del-vault', 'data-del-catalog', 'data-letta-del', 'data-plugin-del', 'data-delete-passkey', 'data-revoke-token', 'data-revoke-node']) {
    for (const agreed of [false, true]) {
      const destroy = fixture();
      destroy.context.test.replaceRefresh(async () => {});
      let asked = 0;
      destroy.context.window.confirm = () => { asked += 1; return agreed; };
      const button = {
        closest(selector) { return selector === `[${attribute}]` ? this : null; },
        getAttribute: (name) => (name === 'data-vm-act' ? 'delete' : 'item'),
        hasAttribute: () => false, setAttribute() {}, removeAttribute() {}, classList: { add() {}, remove() {} }
      };
      await destroy.emit('click', button);
      assert.equal(asked, 1, `${attribute} asks`);
      assert.equal(destroy.requests.length > 0, agreed, `${attribute} obeys the answer`);
    }
  }

  // Only tokens which still work are listed as active.
  const keys = fixture();
  Object.assign(keys.state, { actor: { role: 'owner', scope: 'admin' }, users: [], passkeys: [], tokens: [
    { id: 'live-token', scope: 'admin', expires_at: 9999999999, revoked: false },
    { id: 'gone-token', scope: 'admin', expires_at: 9999999999, revoked: true },
    { id: 'old-token', scope: 'admin', expires_at: 1, revoked: false } ] });
  const security = keys.context.test.viewSecurity();
  assert.match(security, /data-revoke-token="live-token"/);
  assert.doesNotMatch(security, /data-revoke-token="(gone|old)-token"/);
  assert.match(security, /žetoni <span class="muted num">1</);

  const world = fixture();
  Object.assign(world.state, { token: null, departments: [{ id: 'd', name: 'Razvoj', agents: ['a'] }],
    rooms: [{ id: 'r', name: 'Kampanje', kind: 'group', members: ['a', 'b'] }],
    scheduledTasks: [{ id: 's', agent_id: 'a', room_id: 'r', prompt: 'Pripravi <poročilo>', interval_seconds: 3600, max_runs_per_hour: 1, next_run_at: 0, enabled: true }] });
  for (const agent of world.state.agents) Object.assign(agent, { model: 'm', status: 'ready', color: '#000' });
  world.state.selectedWorldNode = null;
  assert.match(world.context.test.viewWorld(), /Kaj se dogaja/);
  world.state.selectedWorldNode = 'auto:schedules';
  const automation = world.context.test.viewWorld();
  assert.match(automation, /Pripravi &lt;poročilo&gt;/, 'automation context shows the escaped prompt');
  assert.match(automation, /vsakih 1 h/);
  assert.match(automation, /data-world-node="room:r"/);

  const f = fixture();
  f.state.mainChatAgentId = 'b';
  assert.equal(f.context.test.reconcileChatSession(), true);
  assert.equal(f.state.activeSessionId, 'sb');
  f.state.sessions = [{ id: 'sa', agent_id: 'a' }, { id: 'unbound', agent_id: null }];
  f.context.test.reconcileChatSession();
  assert.equal(f.state.activeSessionId, null, 'never reuse an unbound session for an explicitly selected agent');

  const race = fixture();
  const pending = {};
  race.context.fetch = url => new Promise(resolve => { pending[url] = resolve; });
  const first = race.context.test.loadActiveSessionMessages(false);
  race.state.activeSessionId = 'sb';
  const second = race.context.test.loadActiveSessionMessages(false);
  const response = content => ({ ok: true, headers: {}, text: async () => JSON.stringify([{ id: 1, role: 'assistant', content }]) });
  pending['/v1/orgs/org/sessions/sb/messages'](response('B reply'));
  await second;
  pending['/v1/orgs/org/sessions/sa/messages'](response('A stale reply'));
  await first;
  assert.equal(race.state.chatMessages[0].text, 'B reply');

  const send = fixture();
  send.state.activeSessionId = null;
  const input = { value: 'hello A', dataset: { draftKey: 'a:new' } };
  send.elements.set('chat-input', input);
  let finishCreate;
  send.context.fetch = async (url, opts) => {
    send.requests.push({ url, body: opts.body && JSON.parse(opts.body) });
    if (url.endsWith('/sessions')) return new Promise(resolve => { finishCreate = () => resolve(responseSession()); });
    if (url.endsWith('/messages')) return { ok: true, text: async () => '{}', headers: {} };
    throw new Error('fixture end');
  };
  const responseSession = () => ({ ok: true, text: async () => JSON.stringify({ id: 'new-a', agent_id: 'a' }), headers: {} });
  const form = { id: 'chat-form', getAttribute() { return 'a'; } };
  const sending = send.emit('submit', form);
  await send.emit('submit', form);
  assert.equal(send.requests.length, 1, 'double-submit must not create duplicate sessions');
  send.state.mainChatAgentId = 'b';
  send.state.activeSessionId = 'sb';
  finishCreate();
  await sending;
  assert.equal(send.requests[1].url, '/v1/orgs/org/sessions/new-a/messages');
  assert.equal(send.state.activeSessionId, 'sb', 'completion must not switch the user back');

  const failed = fixture();
  failed.elements.set('chat-input', { value: 'keep my text', dataset: { draftKey: 'a:sa' } });
  failed.context.fetch = async () => { throw new Error('offline'); };
  await failed.emit('submit', form);
  assert.equal(failed.state.chatDrafts['a:sa'], 'keep my text');
  assert.equal(failed.state.chatSending, false);

  const retrySend = fixture();
  const retryInput = { value: 'uncertain send', dataset: { draftKey: 'a:sa' }, style: {}, scrollHeight: 20 };
  retrySend.elements.set('chat-input', retryInput);
  // A continued session, so both submits reach the message POST and not session creation.
  Object.assign(retrySend.state, { messagesSessionId: 'sa', continueSession: 'sa', chatMessages: [{ role: 'user', text: 'earlier' }] });
  retrySend.context.fetch = async (url, opts) => {
    retrySend.requests.push({ url, headers: opts.headers });
    throw new Error('response lost');
  };
  await retrySend.emit('submit', form);
  retryInput.value = 'uncertain send';
  await retrySend.emit('submit', form);
  assert.deepEqual(retrySend.requests.map((r) => r.url), Array(2).fill('/v1/orgs/org/sessions/sa/messages'));
  assert.ok(retrySend.requests[0].headers['Idempotency-Key']);
  assert.equal(retrySend.requests[0].headers['Idempotency-Key'], retrySend.requests[1].headers['Idempotency-Key'], 'unchanged message retry must reuse its idempotency key');

  // A lost reply in a brand new session is retried in that session, with the same key and body.
  const lost = fixture();
  Object.assign(lost.state, { activeSessionId: null, buildMode: true, profiles: [], departments: [] });
  const lostInput = { value: 'plan it', dataset: { draftKey: 'a:new' }, style: {} };
  lost.elements.set('chat-input', lostInput);
  lost.context.fetch = async (url, opts) => {
    lost.requests.push({ url, headers: opts.headers, body: opts.body });
    if (url.endsWith('/sessions')) return { ok: true, headers: {}, text: async () => JSON.stringify({ id: 'new-a', agent_id: 'a' }) };
    throw new Error('response lost');
  };
  await lost.emit('submit', form);
  lost.state.agents.push({ id: 'c', name: 'C' }); // the builder inventory has changed meanwhile
  lostInput.value = 'plan it';
  await lost.emit('submit', form);
  assert.deepEqual(lost.requests.map((r) => r.url.split('/org/')[1]), ['sessions', 'sessions/new-a/messages', 'sessions/new-a/messages']);
  assert.equal(lost.requests[2].headers['Idempotency-Key'], lost.requests[1].headers['Idempotency-Key']);
  assert.equal(lost.requests[2].body, lost.requests[1].body, 'a reused key never carries a different body');
  lost.state.buildMode = false;
  lostInput.value = 'plan it';
  await lost.emit('submit', form);
  assert.notEqual(lost.requests[3].headers['Idempotency-Key'], lost.requests[2].headers['Idempotency-Key'], 'another mode is another message');

  const typing = fixture();
  typing.state.activeSessionId = null;
  const typingInput = { id: 'chat-input', value: 'first', dataset: { draftKey: 'a:new' }, style: {}, scrollHeight: 20 };
  typing.elements.set('chat-input', typingInput);
  let resolveCreation, failMessage;
  typing.context.fetch = async url => {
    if (url.endsWith('/sessions')) return new Promise(resolve => { resolveCreation = () => resolve({ ok: true, text: async () => '{"id":"created-session","agent_id":"a"}', headers: {} }); });
    return new Promise((_, reject) => { failMessage = () => reject(new Error('offline')); });
  };
  const initialSend = typing.emit('submit', form);
  typingInput.value = 'typed during create';
  await typing.emit('input', typingInput);
  resolveCreation();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(typing.state.chatDrafts['a:created-session'], 'typed during create');
  assert.equal(typingInput.dataset.draftKey, 'a:created-session');
  typingInput.value = 'typed during post';
  await typing.emit('input', typingInput);
  typing.state.mainChatAgentId = 'b';
  typing.state.activeSessionId = 'sb';
  failMessage();
  await initialSend;
  assert.equal(typing.state.chatDrafts['a:created-session'], 'first\n\ntyped during post', 'failure preserves both failed content and newly typed draft');
  assert.equal(typing.state.activeSessionId, 'sb');

  const drafts = fixture();
  await drafts.emit('input', { id: 'chat-input', dataset: { draftKey: 'a:sa' }, value: 'draft', style: {}, scrollHeight: 20 });
  assert.equal(drafts.state.chatDrafts['a:sa'], 'draft');
  drafts.state.chatMessages = [{ text: 'private' }];
  drafts.state.profileRuntimeCache = { private: true };
  drafts.context.test.clearSession();
  assert.equal(drafts.state.chatMessages.length, 0);
  assert.equal(Object.keys(drafts.state.profileRuntimeCache).length, 0);
  assert.equal(Object.keys(drafts.state.chatDrafts).length, 0);

  const creation = fixture();
  for (const [id, value] of Object.entries({ 'ag-name': 'Created once', 'ag-desc': 'role', 'ag-prof': 'p' })) {
    creation.elements.set(id, { value });
  }
  const agentForm = { id: 'agent-form', dataset: {}, querySelectorAll() { return []; }, querySelector() { return null; } };
  let finishAgent;
  creation.context.fetch = async (url, opts) => {
    creation.requests.push({ url, method: opts.method });
    if (url.endsWith('/agents') && opts.method === 'POST') {
      return new Promise(resolve => { finishAgent = () => resolve({ ok: true, text: async () => '{"id":"created"}', headers: {} }); });
    }
    throw new Error('settings unavailable');
  };
  const creating = creation.emit('submit', agentForm);
  await creation.emit('submit', agentForm);
  assert.equal(creation.requests.length, 1, 'duplicate agent form submission must not create a second agent');
  finishAgent();
  await creating;
  assert.equal(creation.state.selectedWorldNode, 'agent:created');
  assert.equal(creation.elements.get('modal-root').hidden, true, 'close create dialog after partial success');
  assert.equal(creation.state.view, 'world', 'allow completing settings on the existing agent');
  assert.match(creation.elements.get('toast').innerHTML, /Agent je ustvarjen/);

  const stream = fixture();
  const events = [];
  const parse = stream.context.test.createSseParser(event => events.push(event));
  parse(': dashboard.refresh\r');
  parse('\nevent: other\r\ndata: dashboard.refresh\r\n\r\nevent: dashboard.');
  assert.equal(events.length, 1);
  assert.equal(events[0].event, 'other');
  parse('refresh\r\ndata: first\r\ndata: second\r\n');
  assert.equal(events.length, 1, 'partial frames cannot trigger refresh');
  parse('\r\n');
  assert.equal(events[1].event, 'dashboard.refresh');
  assert.equal(events[1].data, 'first\nsecond');
  for (let i = 0; i < 10000; i++) parse(': keepalive\n\n');
  assert.equal(events.length, 2, 'idle comments must be discarded');
  assert.throws(() => parse('x'.repeat(16385)), /SSE line exceeds limit/);
  const tooLargeFrame = stream.context.test.createSseParser(() => {});
  assert.throws(() => tooLargeFrame(('data: ' + 'x'.repeat(10000) + '\n').repeat(7)), /SSE frame exceeds limit/);

  const unicodeEvents = [];
  const unicodeParser = stream.context.test.createSseParser(event => unicodeEvents.push(event));
  const unicodeBytes = new TextEncoder().encode('event: dashboard.refresh\ndata: č\n\n');
  const decoder = new TextDecoder();
  for (const byte of unicodeBytes) unicodeParser(decoder.decode(Uint8Array.of(byte), { stream: true }));
  unicodeParser(decoder.decode());
  assert.equal(unicodeEvents[0].data, 'č', 'incremental UTF-8 survives byte-split characters');

  const reconnect = fixture();
  let refreshes = 0, cancellations = 0;
  reconnect.context.test.replaceRefresh(() => { refreshes += 1; });
  const bytes = new TextEncoder().encode('event: dashboard.refresh\ndata: č\n\n');
  const chunks = [bytes.slice(0, bytes.length - 4), bytes.slice(bytes.length - 4, bytes.length - 3), bytes.slice(bytes.length - 3)];
  let requests = 0;
  reconnect.context.fetch = async () => {
    requests += 1;
    return { ok: true, status: 200, headers: { get() { return 'text/event-stream'; } }, body: { getReader() { return {
      async read() { return chunks.length ? { value: chunks.shift(), done: false } : { done: true }; },
      async cancel() { cancellations += 1; }, releaseLock() {}
    }; } } };
  };
  const flush = () => new Promise(resolve => setImmediate(resolve));
  reconnect.context.test.startSse();
  await flush();
  assert.equal(refreshes, 1);
  assert.equal(cancellations, 1);
  assert.equal(reconnect.timers.size, 1, 'EOF must schedule reconnection');
  const retry = reconnect.timers.values().next().value;
  assert.equal(retry.delay, 2000);
  reconnect.timers.clear();
  retry.fn();
  await flush();
  assert.equal(requests, 2);
  const staleRetry = reconnect.timers.values().next().value;
  reconnect.context.test.clearSession();
  assert.equal(reconnect.timers.size, 0, 'logout clears reconnection timer');
  staleRetry.fn();
  await flush();
  assert.equal(requests, 2, 'stale timer must not reconnect after logout');

  const oldStream = fixture();
  let finishOldStream;
  oldStream.context.fetch = async () => new Promise(resolve => { finishOldStream = resolve; });
  oldStream.context.test.startSse();
  oldStream.state.token = 'new-user-token';
  oldStream.state.orgId = 'new-org';
  finishOldStream({ status: 401 });
  await flush();
  assert.equal(oldStream.state.token, 'new-user-token', 'old stream 401 must not log out a newer identity');
  assert.equal(oldStream.timers.size, 0, 'old identity stream must not reconnect');

  const questions = fixture();
  questions.state.actor = { role: 'member', scope: 'write' };
  questions.state.activeRoomId = 'room-a';
  const question = { id: 'q1', room_id: 'room-a', prompt: '<img src=x onerror=alert(1)>', kind: 'boolean', status: 'open', expires_at: Date.now() / 1000 + 600 };
  questions.context.fetch = async (url, opts) => {
    questions.requests.push({ url, headers: opts.headers, body: opts.body && JSON.parse(opts.body) });
    return { ok: true, headers: {}, text: async () => JSON.stringify({ questions: [question], next_before: 8 }) };
  };
  await questions.context.test.loadRoomQuestions(false);
  assert.equal(questions.requests[0].url, '/v1/orgs/org/collaboration/rooms/room-a/questions?limit=50');
  assert.match(questions.context.test.renderRoomQuestions(), /&lt;img/);
  assert.doesNotMatch(questions.context.test.renderRoomQuestions(), /<img/);
  assert.match(questions.context.test.renderRoomQuestions(), />Da<\/button>/);
  questions.state.lang = 'en';
  assert.match(questions.context.test.renderRoomQuestions(), />Yes<\/button>/);
  let finishAnswer;
  questions.context.fetch = async (url, opts) => {
    questions.requests.push({ url, headers: opts.headers, body: JSON.parse(opts.body) });
    return new Promise(resolve => { finishAnswer = () => resolve({ ok: true, headers: {}, text: async () => JSON.stringify({ ...question, status: 'answered', answer: { kind: 'boolean', value: true } }) }); });
  };
  const answering = questions.context.test.answerRoomQuestion('q1', 0);
  await questions.context.test.answerRoomQuestion('q1', 0);
  assert.equal(questions.requests.length, 2, 'prevent duplicate question answers while pending');
  assert.deepEqual(questions.requests[1].body, { answer: { kind: 'boolean', value: true } });
  finishAnswer();
  await answering;
  assert.equal(questions.state.roomQuestions[0].status, 'answered');
  assert.match(questions.context.test.renderRoomQuestions(), /disabled/);
  await questions.context.test.answerRoomQuestion('q1', 1);
  assert.equal(questions.requests.length, 2, 'answered question is immutable');
  questions.state.roomQuestions = [{ ...question, status: 'open' }];
  questions.state.actor.scope = 'read';
  await questions.context.test.answerRoomQuestion('q1', 0);
  assert.equal(questions.requests.length, 2, 'read-only scope cannot answer');
  questions.state.actor.scope = 'write';
  questions.state.actor.role = 'guest';
  await questions.context.test.answerRoomQuestion('q1', 0);
  assert.equal(questions.requests.length, 2, 'guest cannot answer');
  questions.state.actor.role = 'member';
  questions.state.roomQuestions[0].expires_at = 1;
  assert.match(questions.context.test.renderRoomQuestions(), /Expired/);
  await questions.context.test.answerRoomQuestion('q1', 0);
  assert.equal(questions.requests.length, 2, 'expired question cannot answer');

  const questionPages = fixture();
  questionPages.state.activeRoomId = questionPages.state.questionsLoadedRoom = 'room-a';
  questionPages.context.fetch = async (url, opts) => {
    questionPages.requests.push({ url });
    return { ok: true, headers: {}, text: async () => '{"questions":[],"next_before":null}' };
  };
  await questionPages.context.test.loadRoomQuestions(false, 42);
  assert.equal(questionPages.requests[0].url, '/v1/orgs/org/collaboration/rooms/room-a/questions?limit=50&before=42');
  assert.equal(questionPages.state.roomQuestionsBefore, 42);
  await questionPages.context.test.loadRoomQuestions(false, null);
  assert.equal(questionPages.requests[1].url, '/v1/orgs/org/collaboration/rooms/room-a/questions?limit=50');
  assert.equal(questionPages.state.roomQuestionsBefore, null);

  const questionRace = fixture();
  questionRace.state.activeRoomId = 'room-a';
  let finishQuestions;
  questionRace.context.fetch = async () => new Promise(resolve => { finishQuestions = () => resolve({ ok: true, headers: {}, text: async () => JSON.stringify({ questions: [question], next_before: 12 }) }); });
  const loadingQuestions = questionRace.context.test.loadRoomQuestions(false);
  questionRace.state.activeRoomId = 'room-b';
  finishQuestions();
  await loadingQuestions;
  assert.equal(questionRace.state.roomQuestions.length, 0, 'stale room questions cannot appear after room switch');

  const retryQuestion = fixture();
  retryQuestion.state.actor = { role: 'owner', scope: 'admin' };
  retryQuestion.state.activeRoomId = retryQuestion.state.questionsLoadedRoom = 'room-a';
  retryQuestion.state.roomQuestions = [{ ...question, kind: 'choice', choices: ['First', 'Second'] }];
  retryQuestion.context.fetch = async (url, opts) => {
    retryQuestion.requests.push({ url, headers: opts.headers, body: JSON.parse(opts.body) });
    throw new Error('uncertain transport');
  };
  await retryQuestion.context.test.answerRoomQuestion('q1', 1);
  await retryQuestion.context.test.answerRoomQuestion('q1', 0);
  assert.equal(retryQuestion.requests.length, 1, 'uncertain submission only offers the original answer');
  await retryQuestion.context.test.answerRoomQuestion('q1', 1);
  assert.equal(retryQuestion.requests.length, 2);
  assert.equal(retryQuestion.requests[0].headers['Idempotency-Key'], retryQuestion.requests[1].headers['Idempotency-Key']);
  assert.deepEqual(retryQuestion.requests[1].body, { answer: { kind: 'choice', index: 1 } });

  const budget = fixture();
  budget.state.orgBudget = { scope: { kind: 'organization' }, mode: 'observe_only', limit_tokens: 750, revision: 3 };
  assert.equal(budget.context.test.computeMetrics().orgWeeklyLimit, 750);
  budget.elements.set('inp-lim-7d', { value: '500' });
  await budget.emit('submit', { id: 'limits-form' });
  assert.deepEqual(budget.requests[0].body, { limit_tokens: 500, expected_revision: 3 });
  assert.equal((source.match(/userVerification: "required"/g) || []).length, 2, 'registration and authentication request user verification');
  assert.doesNotMatch(source, /userVerification: "preferred"/);

  const schedule = fixture();
  schedule.state.scheduledTasks = [{ id: 'sched', revision: 7 }];
  await schedule.emit('click', {
    closest(selector) { return selector === '[data-toggle-sched]' ? this : null; },
    getAttribute(name) { return name === 'data-toggle-sched' ? 'sched' : '1'; }
  });
  assert.deepEqual(schedule.requests[0].body, { enabled: true, expected_revision: 7 });

  const room = fixture();
  await room.emit('click', { closest(selector) { return selector === '#btn-new-room' ? this : null; } });
  assert.deepEqual(room.requests[0].body.members, ['a', 'b']);
  assert.equal(room.requests[0].body.agent_ids, undefined);
  assert.match(room.context.test.viewSecurity(), /option value="brief"/);
  assert.doesNotMatch(room.context.test.viewSecurity(), /option value="concise"/);

  // A right password on an account with a passkey: the sign-in screen says which second step to take.
  const factor = fixture();
  factor.state.token = null;
  factor.context.fetch = async () => ({ ok: false, status: 401, headers: { get() { return null; } }, text: async () => '{"error":"second_factor_required"}' });
  let focused = false;
  const loginError = {}, details = {};
  for (const [id, el] of [['lg-user', { value: 'owner' }], ['lg-pass', { value: 'x' }], ['lg-mfa', { value: '' }], ['login-error', loginError],
    ['lg-mfa-details', details], ['btn-lg-passkey', { focus() { focused = true; } }]]) factor.elements.set(id, el);
  await factor.emit('submit', { id: 'main-login-form' });
  assert.match(loginError.textContent, /Prijava s Passkey/);
  assert.ok(details.open && focused);
  factor.state.lang = 'en';
  await factor.emit('submit', { id: 'main-login-form' });
  assert.match(loginError.textContent, /Sign in with passkey/);

  // The approval shows everything a plan will write, not a preview of it.
  const whole = fixture();
  Object.assign(whole.state, { profiles: [{ id: 'p', name: 'Claude' }], agents: [], departments: [], catalogItems: [], vaultsState: { vaults: [] } });
  const long = (tail) => 'x'.repeat(1500) + tail;
  const full = whole.context.test.parsePlan('```botbook-plan\n' + JSON.stringify({ new_vaults: [{ name: 'V', description: 'opis-trezorja' }],
    new_skills: [{ name: 'S', content: long('<konec-vescine>') }], agents: [{ name: 'N', profile: 'Claude', role: long('konec-vloge'), first_message: long('konec-sporocila') }] }) + '\n```');
  const approval = whole.context.test.planModalHtml('t', full);
  for (const part of ['opis-trezorja', '&lt;konec-vescine&gt;', 'konec-vloge', 'konec-sporocila', 'Surovi načrt']) assert.ok(approval.includes(part), part);

  // A room message goes to the room the form shows, whatever is selected elsewhere.
  const posted = fixture();
  posted.state.activeRoomId = 'room-b';
  posted.elements.set('room-msg-input', { value: 'pozdrav' });
  await posted.emit('submit', { id: 'room-msg-form', getAttribute: (name) => (name === 'data-room-id' ? 'room-a' : null) });
  assert.match(posted.requests[0].url, /\/collaboration\/rooms\/room-a\/messages$/);

  const roomSend = fixture();
  const roomInput = { value: 'for the room' };
  roomSend.elements.set('room-msg-input', roomInput);
  roomSend.context.test.replaceRefresh(async () => {});
  const roomForm = { id: 'room-msg-form', getAttribute: (name) => (name === 'data-room-id' ? 'room-a' : null) };
  const online = roomSend.context.fetch;
  roomSend.context.fetch = async () => { throw new Error('offline'); };
  await roomSend.emit('submit', roomForm);
  assert.equal(roomInput.value, 'for the room', 'a failed room send keeps the text');
  roomSend.context.fetch = online;
  await roomSend.emit('submit', roomForm);
  assert.equal(roomInput.value, '');

  // Room messages, tasks and departments: one request while pending, the same key on an unchanged retry.
  for (const [id, fields] of [['room-msg-form', { 'room-msg-input': 'hi' }],
    ['task-form', { 'tk-input': 'do it', 'tk-agent': 'a', 'tk-approval': '' }],
    ['dept-form', { 'dp-name': 'Sales', 'dp-desc': '' }]]) {
    const twice = fixture();
    twice.context.test.replaceRefresh(async () => {});
    for (const [field, value] of Object.entries(fields)) twice.elements.set(field, { value });
    const button = {};
    const target = { id, querySelector: () => button, getAttribute: () => 'room-a' };
    let lose;
    twice.context.fetch = (url, opts) => new Promise((_, reject) => { twice.requests.push(opts.headers['Idempotency-Key']); lose = () => reject(new Error('response lost')); });
    const pending = twice.emit('submit', target);
    assert.equal(button.disabled, true, `${id} is disabled while pending`);
    await twice.emit('submit', target);
    assert.equal(twice.requests.length, 1, `${id} double submit`);
    lose(); await pending;
    assert.equal(button.disabled, false);
    const again = twice.emit('submit', target);
    lose(); await again;
    assert.equal(twice.requests[1], twice.requests[0], `${id} retry keeps its key`);
  }

  // Picking a room in the world replaces the previous room's messages.
  const picked = fixture();
  Object.assign(picked.state, { activeRoomId: 'room-a', roomMessages: [{ content: 'only in A' }] });
  const loaded = [];
  let release;
  picked.context.fetch = (url) => new Promise((resolve) => {
    loaded.push(url);
    const reply = () => resolve({ ok: true, headers: { get() { return null; } }, text: async () => JSON.stringify(url.includes('/questions') ? { questions: [] } : { messages: [{ content: 'only in B' }] }) });
    if (url.includes('/questions')) reply(); else release = reply;
  });
  const node = { getAttribute: () => 'room:room-b' };
  const picking = picked.emit('click', { closest: (selector) => (selector === '[data-world-node]' ? node : null) });
  assert.equal(picked.state.activeRoomId, 'room-b');
  assert.equal(picked.state.roomMessages.length, 0, 'no message of the previous room is shown under the new one');
  release(); await picking;
  assert.match(loaded[0], /\/rooms\/room-b\/messages$/);
  assert.equal(picked.state.roomMessages[0].content, 'only in B');

  // Room messages carry their real author, not always the signed-in person's name.
  const authors = fixture();
  Object.assign(authors.state, { userName: 'me', actor: { user_id: 'u1' }, users: [{ id: 'u2', username: 'maja' }] });
  const named = (author) => authors.context.test.authorName({ author });
  assert.equal(named({ kind: 'human', user_id: 'u1' }), 'me');
  assert.equal(named({ kind: 'human', user_id: 'u2' }), 'maja');
  assert.equal(named({ kind: 'human', user_id: 'u3' }), 'Drug uporabnik');
  assert.equal(named({ kind: 'agent', agent_id: 'b' }), 'B');
  authors.state.lang = 'en';
  assert.equal(named({ kind: 'mail' }), 'Email');
  assert.equal(named({ kind: 'bridge' }), 'Another organisation (outside content)');
  assert.equal(named({ kind: 'webhook' }), 'Webhook (outside content)');
  assert.equal(named({ kind: 'something_new' }), 'Unknown source');

  // "Agent is working" ends when its task does, even with another session open.
  const away = fixture();
  const thinking = { startedAt: Date.now(), agentId: 'a', agentName: 'A', sessionId: 'sa', prevBotCount: 0, taskId: 't1' };
  Object.assign(away.state, { chatThinking: thinking, activeSessionId: 'sb', mainChatAgentId: 'b', view: 'overview' });
  assert.deepEqual([...away.context.test.workingAgents([])], ['a'], 'the pill names the agent the message went to');
  let sentState = 'running';
  away.context.fetch = async (url) => ({ ok: true, headers: { get() { return null; } }, text: async () => JSON.stringify(
    /\/tasks(\?|$)/.test(url) ? { tasks: [{ id: 't1', agent_id: 'a', state: sentState }] } : {}) });
  await away.context.test.refresh();
  assert.ok(away.state.chatThinking, 'still waiting while the task runs');
  sentState = 'completed';
  await away.context.test.refresh();
  assert.equal(away.state.chatThinking, null);

  // Malformed agent output is refused or defaulted, never thrown into the chat view.
  const odd = fixture();
  Object.assign(odd.state, { profiles: [], departments: [] });
  const block = (tag, value) => `\`\`\`botbook-${tag}\n${JSON.stringify(value)}\n\`\`\``;
  const trap = { toString: 1 };
  for (const bad of [{ agents: [null] }, { new_skills: ['x'] }, { delete_agents: [trap] }, { departments: [{ name: trap }] }]) {
    assert.ok(odd.context.test.parsePlan(block('plan', bad)).errors, JSON.stringify(bad));
  }
  const tamed = odd.context.test.parseDesign(block('design', { title: trap, background: trap,
    layers: [{ type: 'text', fill: trap, text: trap, font: 'constructor', keys: [null, { t: 1, ease: 'constructor' }, { t: 2, ease: trap }] }] }));
  assert.equal(tamed.layers[0].font, 'sans');
  assert.equal(tamed.layers[0].keys.map((k) => k.ease).join(), 'inout,inout,inout');
  assert.match(odd.context.test.designStageSvg(tamed, 'scene'), /<svg/);
  assert.ok(odd.context.test.parseDesign(block('design', { layers: [{ type: 'path', d: trap }] })).errors);
  assert.match(odd.context.test.safeCard(() => { throw new Error('boom'); }, {}, 'planInvalid'), /role="alert"/);

  const used = fixture();
  used.state.orgBudgetUsage = { observed_tokens: 12345 };
  assert.equal(used.context.test.computeMetrics().tokens7d, 12345);
  assert.match(used.context.test.viewOverview(), /12\.345/);

  // A dashboard is posted only into the frame which asked for it; inline srcdoc cannot run under the page policy.
  assert.doesNotMatch(source, /srcdoc="/);
  const dash = fixture();
  const posts = [];
  const frame = { contentWindow: { postMessage: (data) => posts.push(data) }, getAttribute: () => '<p>doc</p>' };
  dash.context.document.querySelectorAll = () => [frame];
  for (const source of [{}, frame.contentWindow]) dash.listeners['window:message'][0]({ data: 'botbook-dashboard-ready', source });
  assert.equal(posts.length, 1);
  assert.equal(posts[0].dashboard, '<p>doc</p>');

  // Adding a passkey needs the password, sent with the registration.
  const enrol = fixture();
  Object.assign(enrol.context, { atob, btoa, navigator: { credentials: { create: async () => ({ rawId: new Uint8Array([1]), response: { getPublicKey: () => new Uint8Array([2]), clientDataJSON: new Uint8Array([3]) } }) } } });
  enrol.context.window.prompt = () => 'Mac';
  const addPasskey = { closest(selector) { return selector === '#btn-add-passkey' ? this : null; } };
  await enrol.emit('click', addPasskey);
  assert.equal(enrol.requests.length, 0, 'no password, no registration');
  enrol.elements.set('passkey-pass', { value: 'pw', focus() {} });
  enrol.context.fetch = async (url, opts) => { enrol.requests.push({ url, body: opts.body && JSON.parse(opts.body) }); return { ok: true, headers: { get() { return null; } }, text: async () => JSON.stringify({ challenge: 'AA', user_id: 'AA', user_name: 'o' }) }; };
  await enrol.emit('click', addPasskey);
  assert.equal(enrol.requests.find((r) => r.url.endsWith('/register/finish')).body.password, 'pw');

  // Only an administrator's builder request asks the server for the setup-builder mark.
  for (const [scope, mark] of [['admin', true], ['write', undefined]]) {
    const builder = fixture();
    Object.assign(builder.state, { buildMode: true, actor: { role: scope === 'admin' ? 'owner' : 'member', scope }, profiles: [], departments: [] });
    builder.elements.set('chat-input', { value: 'naredi ekipo', dataset: { draftKey: 'a:sa' }, style: {} });
    await builder.emit('submit', { id: 'chat-form', getAttribute: () => 'a' });
    assert.equal(builder.requests.find((r) => r.url.endsWith('/messages') && r.method === 'POST').body.setup_builder, mark);
  }
  // Recovery codes stay on screen until the owner dismisses them, and can be copied or downloaded.
  const mfa = fixture();
  mfa.elements.set('totp-confirm-pass', { value: 'pw' });
  mfa.elements.set('totp-confirm-code', { value: '123456' });
  mfa.context.fetch = async (url) => ({ ok: true, headers: { get() { return null; } }, text: async () => (url.endsWith('/totp/confirm') ? JSON.stringify({ recovery_codes: ['bb_one', 'bb_two'] }) : '[]') });
  await mfa.emit('click', { closest(selector) { return selector === '#btn-totp-confirm' ? this : null; } });
  const codesBox = mfa.elements.get('modal-root');
  assert.match(codesBox.innerHTML, /data-copy-text="bb_one\nbb_two"[^]*download="botbook-recovery-codes\.txt"/);
  await mfa.emit('click', { id: 'modal-root', sticky: codesBox.sticky, closest: () => null });
  assert.equal(codesBox.hidden, false, 'a backdrop click keeps the codes');

  // A Telegram bot is listed as a trigger of the agent whose session it feeds.
  const tgWorld = fixture();
  Object.assign(tgWorld.state, { telegramChannels: [{ id: 'tg', name: 'Bot', enabled: true, session_id: 'sa' }], selectedWorldNode: 'agent:a' });
  assert.match(tgWorld.context.test.viewWorld(), /class="w-alert" data-world-node="auto:telegram"/);
  tgWorld.state.selectedWorldNode = 'agent:b';
  assert.doesNotMatch(tgWorld.context.test.viewWorld(), /class="w-alert" data-world-node="auto:telegram"/);

  // The toast and the dialog root sit outside the app shell, so they also show on the sign-in screen.
  const page = fs.readFileSync(path.join(__dirname, '../web/index.html'), 'utf8');
  assert.match(page.slice(page.indexOf('id="app"')), /\n  <\/div>\n[^]*id="modal-root"[^]*id="toast"/);

  // A dialog takes focus, makes the page behind it inert, closes on Escape and gives focus back.
  const kbd = fixture();
  const focusLog = [];
  const app = {};
  kbd.elements.set('app', app);
  Object.assign(kbd.elements.get('modal-root'), { hidden: true, querySelector: () => ({ focus: () => focusLog.push('dialog') }) });
  kbd.context.document.activeElement = { isConnected: true, focus: () => focusLog.push('opener') };
  await kbd.emit('click', { closest(selector) { return selector === '#btn-fresh-start' ? this : null; } });
  assert.equal(app.inert, true);
  assert.match(kbd.elements.get('modal-root').innerHTML, /aria-labelledby="modal-title"[^]*<h2 id="modal-title"[^]*aria-label="Zapri"/);
  for (const fn of kbd.listeners.keydown) fn({ key: 'Escape', target: {}, preventDefault() {} });
  assert.equal(kbd.elements.get('modal-root').hidden, true);
  assert.equal(app.inert, false);
  assert.deepEqual(focusLog, ['dialog', 'opener']);
  assert.doesNotMatch(source, /data-close-modal type="button">\$\{svgIcon/, 'every icon-only close button has a name');

  // Signing out leaves nothing for the next user: no late state kbd, and the coding form is per user.
  const shared = fixture();
  const browserKv = new Map([['botbook.coding.org', JSON.stringify({ prompt: 'legacy prompt' })]]);
  shared.context.localStorage = { getItem: (k) => (browserKv.has(k) ? browserKv.get(k) : null), setItem: (k, v) => browserKv.set(k, String(v)), removeItem: (k) => browserKv.delete(k) };
  shared.state.userName = 'Ana';
  assert.equal(shared.context.test.coding().prompt, 'legacy prompt');
  assert.deepEqual([...browserKv.keys()], ['botbook.coding.org.ana']);
  Object.assign(shared.state, { buildMode: true, designMode: true, continueSession: 'sa' });
  shared.context.test.clearSession();
  for (const key of ['buildMode', 'designMode', 'continueSession', 'coding', 'codingKey']) assert.equal(shared.state[key], undefined, key);
  Object.assign(shared.state, { orgId: 'org', userName: 'bor' });
  assert.equal(shared.context.test.coding().prompt, '');

  {
  // The main-chat agent chosen earlier comes back after a reload.
  const chosen = fixture();
  chosen.state.mainChatAgentId = null;
  chosen.context.localStorage.getItem = (k) => (k === 'botbook_main_agent_id' ? 'b' : null);
  chosen.context.fetch = async (url) => ({ ok: true, headers: { get() { return null; } }, text: async () => (url.endsWith('/orgs/org/agents') ? JSON.stringify([{ id: 'a', name: 'A' }, { id: 'b', name: 'B' }]) : '[]') });
  await chosen.context.test.refresh();
  assert.equal(chosen.state.mainChatAgentId, 'b');
  }

  {
  // Usage covers every profile, the chart is per minute, and no speed is invented.
  const nums = fixture();
  const now = Math.floor(Date.now() / 1000);
  const many = Array.from({ length: 12 }, (_, i) => ({ id: `p${i}`, name: `P${i}`, kind: 'claude_cli' }));
  const asked = [];
  nums.context.fetch = async (url) => {
    asked.push(url);
    const body = url.endsWith('/orgs/org/profiles') ? many : url.endsWith('/profiles/p11/usage') ? { attempts: [{ started_at: now - 200, finished_at: now - 190, tokens: { input: 5, output: 5 } }] } : [];
    return { ok: true, headers: { get() { return null; } }, text: async () => JSON.stringify(body) };
  };
  await nums.context.test.refresh();
  await nums.context.test.refresh();
  assert.ok(asked.some((u) => u.endsWith('/profiles/p11/usage')));
  assert.deepEqual([...nums.state.tpmSeries], [0, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0]);
  assert.match(nums.context.test.viewOverview(), /style="width:0%"/);
  }

  {
  // Small robustness cases.
  const small = fixture();
  small.state.chatMessages = [{ role: 'user', text: 'hello [[botbook-design]] hidden brief', taskId: 't' }];
  assert.doesNotMatch(small.context.test.viewOverview(), /hidden brief/);
  small.state.selectedWorldNode = 'agent:gone';
  assert.doesNotMatch(small.context.test.viewWorld(), /Kaj ga lahko sproži/);
  small.state.desktopContainers = { containers: [{ name: 'b', url: 'https://0.0.0.0:3002' }] };
  small.context.test.openNewDesktopVmModal();
  assert.match(small.elements.get('modal-root').innerHTML, /id="vm-port"[^>]*value="3003"/);
  small.elements.set('dp-name', { value: 'D' });
  small.elements.set('dp-desc', { value: '' });
  small.elements.set('dp-desk', { value: 'node' });
  small.context.fetch = async (url) => ({ ok: !url.endsWith('/sandbox-node'), status: 409, headers: { get() { return null; } }, text: async () => (url.endsWith('/departments') ? '{"id":"d1"}' : '[]') });
  await small.emit('submit', { id: 'dept-form' });
  assert.equal(small.elements.get('modal-root').hidden, true, 'a created department closes the form');
  // Only an HTTP 401 signs out; the words in a message do not.
  small.context.test.replaceRender(() => { throw new Error('unauthorized word 401'); });
  await small.context.test.refresh().catch(() => {});
  assert.equal(small.state.token, 'token');
  }

  {
  // The chat says when a task waits for a person or another agent.
  const held = fixture();
  held.state.chatMessages = [{ role: 'user', text: 'go', taskId: 't' }];
  for (const [state, label, target] of [['waiting_question', 'Čaka odgovor človeka', 'rooms'], ['waiting_bus', 'Čaka drugega agenta', 'tasks']]) {
    held.state.tasks = [{ id: 't', agentId: 'a', state }];
    const feed = held.context.test.renderChatFeedMessages('A', held.state.agents[0]);
    assert.match(feed, new RegExp(`${label}[^]*data-nav="${target}"`));
  }
  }

  {
  // Every style variable in use is declared.
  const styled = ['../web/app.css', '../web/index.html'].map((f) => fs.readFileSync(path.join(__dirname, f), 'utf8')).join('') + source;
  const missing = [...new Set([...styled.matchAll(/var\((--[a-z0-9-]+)/g)].map((m) => m[1]))].filter((name) => !styled.includes(`${name}:`));
  assert.deepEqual(missing, []);
  }

  {
  // People, mail rules and bridges are named, not printed as raw ids.
  const named = fixture();
  const uid = '0f8fad5b-d9cb-469f-a165-70867728950e';
  named.state.users = [{ id: uid, username: 'ana' }];
  assert.equal(named.context.test.personName(uid), 'ana');
  named.state.users = [];
  assert.equal(named.context.test.personName(uid), 'drug uporabnik');
  Object.assign(named.state, { mailRules: [{ id: uid, mailbox: 'INBOX', host: 'mail.test' }], bridges: [{ id: uid, destination_organization_id: uid }] });
  const page = named.context.test.viewIntegrations();
  assert.match(page, /INBOX · mail\.test[^]*|Organizacija 0f8fad5b/);
  assert.match(page, /Organizacija 0f8fad5b</);
  assert.match(page, /INBOX · mail\.test</);
  assert.ok(!page.includes(`>${uid}<`));
  }

  {
  // Editing an endpoint keeps its source and switch, and never drops a saved key silently.
  const edit = fixture();
  edit.state.profiles = [{ id: 'p', endpoint: { source: 'api_key', enabled: false, api_key_opt_in: true, api_key_configured: true } }];
  edit.elements.set('ep-origin', { value: 'https://api.test' });
  edit.elements.set('ep-model', { value: 'm' });
  const form = { id: 'endpoint-edit-form', getAttribute: (n) => (n === 'data-profile-id' ? 'p' : '3') };
  edit.context.test.replaceRefresh(async () => {});
  await edit.emit('submit', form);
  assert.equal(edit.requests.length, 0);
  edit.elements.set('ep-key', { value: 'test-key' });
  await edit.emit('submit', form);
  const sentBody = edit.requests[0].body;
  assert.deepEqual([sentBody.source, sentBody.enabled, sentBody.api_key_opt_in, sentBody.api_key], ['api_key', false, true, 'test-key']);
  }

  {
  // Measuring a long scene yields, and stops once its stage is gone.
  const heavy = fixture();
  let clock = 0;
  heavy.context.Date = { now: () => (clock += 100) };
  let turns = 0;
  heavy.context.setTimeout = (fn) => { turns += 1; fn(); };
  const stage = { isConnected: false, getAnimations: () => [], getBoundingClientRect: () => ({ width: 100 }) };
  assert.equal(await heavy.context.test.measureStage(stage, { duration: 20, width: 100, height: 100, layers: [] }, { id: 'scene', w: 100, h: 100 }), null);
  assert.equal(turns, 1);
  }

  {
    // F-06: a burst of refresh requests runs one refresh, then exactly one more.
    const burst = fixture();
    const meCalls = () => burst.requests.filter((r) => /\/auth\/me$/.test(r.url)).length;
    const runs = [burst.context.test.refresh(), burst.context.test.refresh(), burst.context.test.refresh()];
    await Promise.all(runs);
    await new Promise((r) => setImmediate(r));
    await burst.context.test.refresh();
    assert.equal(meCalls(), 3, 'three overlapping refreshes coalesce into two runs, then a new one runs');
  }

  {
    // F-30: sign-in folders follow the profile id; a stale save lock expires.
    const gen = fixture();
    gen.state.profiles = [{ id: 'p1', name: 'Šola', kind: 'claude_cli' }, { id: 'p2', name: 'Ščola', kind: 'claude_cli' }];
    gen.state.desktopContainers = { containers: [] };
    gen.context.test.coding();
    Object.assign(gen.state.coding, { name: 'Zaklep', prompt: 'x', repo: 'https://github.com/example/repo.git', autoPush: true, ownBranches: true, team: [{ count: 1, model: 'claude-sonnet-5-5', effort: 'low', role: '' }] });
    const one = gen.context.test.codingScript({ ...gen.state.coding, profile: 'p1' }).script;
    const two = gen.context.test.codingScript({ ...gen.state.coding, profile: 'p2' }).script;
    assert.match(one, /\.botbook-profiles\/p1"/);
    assert.match(two, /\.botbook-profiles\/p2"/);
    assert.match(one, /\.save-lock" -maxdepth 0 -mmin \+10/, 'stale save lock expires');
  }

  {
    // F-21: every text key used in the UI exists in both languages, and placeholders are filled.
    const { T, tr, state: st } = fixture().context.test;
    const keys = new Set([...source.matchAll(/\btr\("([A-Za-z0-9_]+)"/g)].map((m) => m[1]));
    const missing = [...keys].filter((k) => !T.sl[k] || !T.en[k]);
    assert.deepEqual(missing, [], 'tr() keys without a Slovenian and an English text');
    const page = fs.readFileSync(path.join(__dirname, '../web/index.html'), 'utf8');
    const pageKeys = [...page.matchAll(/data-i18n(?:-ph|-title|-aria)?="([A-Za-z0-9_]+)"/g)].map((m) => m[1]);
    assert.ok(pageKeys.length >= 10, 'index.html uses translation keys');
    assert.deepEqual(pageKeys.filter((k) => !T.sl[k] || !T.en[k]), [], 'index.html keys without both texts');
    for (const k of Object.keys(T.sl)) assert.equal([...(T.sl[k].match(/\{\w+\}/g) || [])].sort().join(), [...((T.en[k] || '').match(/\{\w+\}/g) || [])].sort().join(), `placeholders of ${k}`);
    st.lang = 'en';
    assert.equal(tr('x_unknown'), 'x_unknown');
  }

  {
    // F-21: converted screens render no Slovenian text in English mode (empty and filled state).
    const en = fixture();
    en.state.lang = 'en';
    const screens = { chat: () => en.context.test.viewChat(), mainChat: () => en.context.test.viewMainChat(), rooms: () => en.context.test.viewRooms(), world: () => en.context.test.viewWorld() };
    screens.profiles = () => en.context.test.viewProfiles();
    screens.profilesFilled = () => { en.state.profiles = [{ id: 'p', name: 'P', kind: 'claude_cli', status: 'ready', model: 'm', origin: 'o' }, { id: 'q', name: 'Q', kind: 'openai_endpoint', status: 'unconfigured', model: 'm', origin: 'o' }]; en.state.localModelsStatus = { enabled: true, reachable: false, models: [] }; try { return en.context.test.viewProfiles(); } finally { en.state.profiles = []; en.state.localModelsStatus = null; } };
    const modal = (open) => () => { en.elements.get('modal-root').innerHTML = ''; open(); return en.elements.get('modal-root').innerHTML; };
    screens.newTask = modal(() => en.context.test.openNewTaskModal());
    screens.newAgentNoProfile = modal(() => { en.state.profiles = []; en.context.test.openNewAgentModal(); });
    screens.newAgent = modal(() => { en.state.profiles = [{ id: 'p', name: 'P', kind: 'claude_cli', status: 'ready', model: 'm' }]; try { en.context.test.openNewAgentModal(); } finally { en.state.profiles = []; } });
    screens.security = () => { en.state.users = [{ username: 'u', role: 'member' }]; en.state.preferences = {}; en.state.passkeys = []; return en.context.test.viewSecurity(); };
    screens.overview = () => en.context.test.viewOverview();
    screens.usage = () => en.context.test.viewUsage();
    screens.integrations = () => en.context.test.viewIntegrations();
    screens.machinesEmpty = () => { en.state.desktopContainers = { containers: [], enabled: true }; return en.context.test.viewMachines(); };
    screens.machines = () => { en.state.desktopContainers = { containers: [{ name: 'botbook-desktop-x', state: 'running', url: 'http://h:1' }, { name: 'botbook-desktop-y', state: 'starting' }], enabled: true, docker_reachable: true }; en.state.remoteNodes = [{ id: 'n1', label: '', state: 'approved' }]; try { return en.context.test.viewMachines(); } finally { en.state.remoteNodes = []; } };
    screens.vaultsEmpty = () => en.context.test.viewVaultsCatalog();
    screens.vaults = () => { en.state.vaultsState = { vaults: [{ id: 'v', name: 'V', access_mode: 'read_only', assigned_agent_ids: [], assigned_department_ids: [] }], universal_skill: { name: 'S', filename: 's.md', content: 'x' } }; en.state.catalogItems = [{ id: 'c', kind: 'skill', name: 'N', description: '', created_by: 'u' }]; try { return en.context.test.viewVaultsCatalog(); } finally { en.state.vaultsState = { vaults: [] }; en.state.catalogItems = []; } };
    screens.dashboard = () => en.context.test.viewAgentDashboard();
    screens.profileModal = modal(() => en.context.test.openProfileModal());
    screens.deptModal = modal(() => en.context.test.openNewDeptModal());
    screens.vmModal = modal(() => { en.state.desktopContainers = { containers: [] }; en.context.test.openNewDesktopVmModal(); });
    screens.machineModal = modal(() => en.context.test.openNewMachineModal());
    for (const node of ['org:main', 'agent:a', 'policy', 'auto:mail', 'room:r']) screens[`world ${node}`] = () => { en.state.selectedWorldNode = node; return en.context.test.viewWorld(); };
    for (const [name, view] of Object.entries(screens)) {
      for (const agents of [[], [{ id: 'a', name: 'A', model: 'm', color: '#000', description: '' }]]) {
        en.state.agents = agents; en.state.sessions = []; en.state.chatMessages = []; en.state.rooms = agents.length ? [{ id: 'r', name: 'R' }] : [];
        const html = view();
        assert.deepEqual(html.match(/[^<>]{0,25}(?:[čšžČŠŽ]|\b(?:Ni|Dodaj|Zaženi|Prekliči|Shrani|Uredi|Odpri|Brez|Preveri|Pripravljen|Napaka|Soba|Nov|Nova)\b)[^<>]{0,25}/g), null, `${name} shows Slovenian text in English`);
      }
    }
  }

  {
    // F-21: the chosen language is saved and read back.
    const lang = fixture();
    const saved = {};
    lang.context.localStorage = { getItem: (k) => saved[k] || null, setItem: (k, v) => { saved[k] = v; }, removeItem() {} };
    assert.equal(lang.context.test.savedLang(), 'sl');
    lang.context.test.switchLang();
    assert.equal(saved.botbook_lang, 'en');
    assert.equal(lang.context.test.savedLang(), 'en');
    assert.equal(lang.state.lang, 'en');
  }

  {
    // F-21: server error codes are shown as text of the chosen language; other messages stay as they are.
    const er = fixture();
    assert.equal(er.context.test.errText(new Error('rate_limited')), 'Preveč poskusov; poskusite pozneje');
    er.state.lang = 'en';
    assert.equal(er.context.test.errText(new Error('rate_limited')), 'Too many attempts; try later');
    assert.equal(er.context.test.errText(new Error('something odd')), 'something odd');
  }

  {
    // Proactivity: presets, own text, consent, the exact PUT body and hidden triggers.
    const pro = fixture();
    pro.context.TextEncoder = TextEncoder;
    const { test } = pro.context;
    const fields = { 'proact-level': { id: 'proact-level', value: 'high' }, 'proact-interval': { value: '3600' }, 'proact-text': { value: '' },
      'proact-consent': { checked: false }, 'proact-fields': { hidden: true }, 'proact-hint': {} };
    for (const [id, el] of Object.entries(fields)) pro.elements.set(id, el);
    const pick = async (level) => { fields['proact-level'].value = level; await pro.emit('change', { ...fields['proact-level'], closest: () => null, hasAttribute: () => false, getAttribute: () => null }); };

    await pick('high');
    assert.equal(fields['proact-interval'].value, '900');
    assert.equal(fields['proact-text'].value, test.T.sl.proactDefault_high);
    assert.equal(fields['proact-fields'].hidden, false);
    fields['proact-text'].value = test.T.en.proactDefault_high;
    await pick('low');
    assert.equal(fields['proact-interval'].value, '14400');
    assert.equal(fields['proact-text'].value, test.T.sl.proactDefault_low, 'a default of either language is replaced');
    fields['proact-text'].value = 'Moje besedilo č';
    await pick('medium');
    assert.equal(fields['proact-text'].value, 'Moje besedilo č', 'own text is never overwritten');

    const form = { id: 'proactivity-form', getAttribute: () => 'a', querySelector: () => null };
    pro.state.proactivity = {};
    await pro.emit('submit', form);
    assert.equal(pro.requests.length, 0, 'no save without consent');
    fields['proact-consent'].checked = true;
    fields['proact-text'].value = 'č'.repeat(4097);
    await pro.emit('submit', form);
    assert.equal(pro.requests.length, 0, 'the limit counts bytes');
    fields['proact-text'].value = 'Moje besedilo č';
    test.replaceRefresh(() => {});
    await pro.emit('submit', form);
    assert.equal(pro.requests[0].url.endsWith('/v1/orgs/org/agents/a/proactivity'), true);
    assert.equal(pro.requests[0].method, 'PUT');
    assert.deepEqual(pro.requests[0].body, { level: 'medium', instructions: 'Moje besedilo č', interval_seconds: 3600, consent: true });

    await pick('off');
    assert.equal(fields['proact-fields'].hidden, true);
    await pro.emit('submit', form);
    assert.equal(pro.requests.length, 1, 'no row: nothing to switch off');
    pro.state.proactivity = { a: { agent_id: 'a', level: 'medium', enabled: true } };
    await pro.emit('submit', form);
    assert.deepEqual(pro.requests[1].body, { level: 'off', instructions: 'Moje besedilo č', interval_seconds: 3600, consent: false });

    const agent = { id: 'a', description: '' };
    pro.state.actor = { role: 'member' };
    assert.equal(test.proactivityFormHtml(agent), '', 'administrators only');
    pro.state.actor = { role: 'admin' };
    pro.state.proactivity = { a: { agent_id: 'a', level: 'high', enabled: false, instructions: 'moje', interval_seconds: 1234, next_run_at: 1 } };
    const html = test.proactivityFormHtml(agent);
    assert.match(html, /value="off" selected/);
    assert.match(html, />moje<\/textarea>/);
    assert.match(html, /value="1234" selected/);
    assert.doesNotMatch(html, /id="proact-consent" checked/);

    const shown = test.visibleMessages({ messages: [{ content: '{"kind":"proactive_check"}' }, { content: '{"kind":"scheduled_organization_collaboration"}' }, { content: 'hello {"kind":"proactive_check"}' }] });
    assert.equal(shown.length, 1);
    assert.deepEqual(Object.keys(test.T.sl).filter((k) => k.startsWith('proact')), Object.keys(test.T.en).filter((k) => k.startsWith('proact')));
  }

  console.log('PASS: chat/agent submission, drafts/logout, bounded SSE/reconnect, room question permissions/expiry/retry, budget/schedule/preferences and passkey contracts');
})().catch(error => { console.error(error); process.exitCode = 1; });
