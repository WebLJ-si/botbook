"use strict";

(() => {
  const ICONS = {
    chat: "M21 15a2 2 0 01-2 2H7l-4 4V5a2 2 0 012-2h14a2 2 0 012 2z",
    net: "M12 5a2 2 0 100-4 2 2 0 000 4zM5 21a2 2 0 100-4 2 2 0 000 4zM19 21a2 2 0 100-4 2 2 0 000 4zM12 5v6M12 11l-6 6M12 11l6 6",
    home: "M3 11l9-8 9 8M5 10v10h14V10",
    bars: "M18 20V10M12 20V4M6 20v-6",
    tasks: "M9 11l3 3 8-8M20 12v7a2 2 0 01-2 2H6a2 2 0 01-2-2V7a2 2 0 012-2h9",
    key: "M21 2l-2 2m-7.6 7.6a5.5 5.5 0 11-7.8 7.8 5.5 5.5 0 017.8-7.8zm0 0L15.5 7.5m0 0l3 3L22 7l-3-3m-3.5 3.5L19 4",
    shield: "M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z",
    send: "M22 2L11 13M22 2l-7 20-4-9-9-4 20-7z",
    more: "M5 12h.01M12 12h.01M19 12h.01M6 12a1 1 0 11-2 0 1 1 0 012 0zm7 0a1 1 0 11-2 0 1 1 0 012 0zm7 0a1 1 0 11-2 0 1 1 0 012 0z",
    plus: "M12 5v14M5 12h14",
    x: "M18 6L6 18M6 6l12 12",
    bolt: "M13 2L3 14h9l-1 8 10-12h-9l1-8z",
    check: "M9 12l2 2 4-4M21 12a9 9 0 11-18 0 9 9 0 0118 0z",
    refresh: "M23 4v6h-6M1 20v-6h6M3.5 9a9 9 0 0114.8-3.4L23 10M1 14l4.7 4.4A9 9 0 0020.5 15"
  };

  const T = {
    sl: {
      navWork: "Delo",
      navSystem: "Sistem",
      chat: "Chat",
      world: "Svet",
      overview: "Pregled",
      usage: "Poraba & TPM",
      tasks: "Opravila",
      profiles: "Profili & Modeli",
      security: "Varnost",
      more: "Več",
      login: "Prijava",
      connected: "Povezano",
      previewBadge: "Predogled (vzorčni podatki)",
      liveBadge: "Povezano z Botbook API",
      greeting: "Dober dan",
      overviewSub: "Pregled žetonov na minuto (TPM), aktivnih agentov in nalog.",
      kpiTpm: "Žetoni / min (TPM)",
      kpiTps: "Hitrost generiranja",
      kpiTotal: "Skupaj žetonov",
      kpiCache: "Predpomnilnik & Agenti",
      tpmHistory: "Pretok žetonov (TPM · zadnjih 12 min)",
      modelThroughput: "Hitrost po modelih",
      attention: "Potrebuje pozornost",
      recentActivity: "Zadnja aktivnost agentov",
      chatTitle: "Glavni chat",
      chatSub: "Manager · povezan z lokalnimi in CLI agenti",
      chatPlaceholder: "Napiši nalogo ali vprašanje za agenta...",
      send: "Pošlji",
      worldTitle: "Svet agentov",
      worldSub: "Prikaz komunikacije in pretoka žetonov v živo. Tapni agenta za podrobnosti.",
      profilesTitle: "Profili in lokalni modeli",
      profilesSub: "Podprti lokalni modeli (Qwen3-Coder-30B-A3B-Instruct Q5_K_M, Qwen3.6-35B-A3B) ter CLI gonilniki (Antigravity, Codex, Claude).",
      newProfile: "Nov profil",
      quickPresets: "Priporočeni lokalni modeli (1-klik nastavitev)",
      usePreset: "Nastavi profil",
      usageTitle: "Poraba žetonov in TPM",
      usageSub: "Zabeleženi poskusi, žetoni na minuto (TPM), hitrost (tok/s) in ocena stroška.",
      usageNotice: "Evidenca zabeleženih poskusov. Če cenik profila ni nastavljen, strošek ostane neznan (nikoli lažno 0 €).",
      tasksTitle: "Opravila",
      tasksSub: "Čakalna vrsta nalog in odobritve.",
      approve: "Odobri",
      securityTitle: "Varnost in povezava z API",
      securitySub: "Žeton je shranjen izključno v pomnilniku brskalnika. Ob osvežitvi strani se samodejno izbriše.",
      username: "Uporabniško ime",
      password: "Geslo",
      mfaCode: "MFA koda (neobvezno)",
      connectApi: "Prijava v strežnik",
      logout: "Odjava",
      unknown: "neznano",
      inputLbl: "Vhod",
      cachedLbl: "Predpomnjeno",
      outputLbl: "Izhod",
      stateLbl: "Stanje",
      driverLbl: "Model / Gonilnik",
      speedLbl: "Hitrost",
      costLbl: "Strošek",
      close: "Zapri",
      save: "Shrani",
      profileName: "Ime profila",
      driverKind: "Gonilnik",
      endpointOrigin: "Lokalni naslov (loopback)",
      modelName: "Ime modela",
      animOn: "Animacije vklopljene",
      animOff: "Animacije izklopljene",
      noTasks: "Ni opravil v tem filtru.",
      all: "Vsa",
      running: "V teku",
      awaiting: "Čaka odobritev",
      done: "Končano"
    },
    en: {
      navWork: "Work",
      navSystem: "System",
      chat: "Chat",
      world: "World",
      overview: "Overview",
      usage: "Usage & TPM",
      tasks: "Tasks",
      profiles: "Profiles & Models",
      security: "Security",
      more: "More",
      login: "Sign in",
      connected: "Connected",
      previewBadge: "Preview (sample data)",
      liveBadge: "Connected to Botbook API",
      greeting: "Good day",
      overviewSub: "Live tokens per minute (TPM), active agents, and tasks.",
      kpiTpm: "Tokens / min (TPM)",
      kpiTps: "Generation speed",
      kpiTotal: "Total tokens",
      kpiCache: "Cache hit & Agents",
      tpmHistory: "Token throughput (TPM · last 12 min)",
      modelThroughput: "Throughput by model",
      attention: "Needs attention",
      recentActivity: "Recent agent activity",
      chatTitle: "Main chat",
      chatSub: "Manager · connected to local and CLI agents",
      chatPlaceholder: "Write a task or question for the agent...",
      send: "Send",
      worldTitle: "Agent world",
      worldSub: "Live view of agent collaboration and token flow. Tap any agent to inspect.",
      profilesTitle: "Profiles & local models",
      profilesSub: "Supports local models (Qwen3-Coder-30B-A3B-Instruct Q5_K_M, Qwen3.6-35B-A3B) and CLI drivers (Antigravity, Codex, Claude).",
      newProfile: "New profile",
      quickPresets: "Recommended local models (1-tap setup)",
      usePreset: "Configure profile",
      usageTitle: "Token usage & TPM",
      usageSub: "Recorded execution attempts, tokens per minute (TPM), tok/s speed, and cost estimate.",
      usageNotice: "Recorded attempt ledger. When no rate schedule is configured, cost stays unknown (never fake 0 €).",
      tasksTitle: "Tasks",
      tasksSub: "Task queue and approvals.",
      approve: "Approve",
      securityTitle: "Security & API connection",
      securitySub: "Bearer token is kept in memory only and cleared automatically on page reload.",
      username: "Username",
      password: "Password",
      mfaCode: "MFA code (optional)",
      connectApi: "Sign in to server",
      logout: "Sign out",
      unknown: "unknown",
      inputLbl: "Input",
      cachedLbl: "Cached",
      outputLbl: "Output",
      stateLbl: "State",
      driverLbl: "Model / Driver",
      speedLbl: "Speed",
      costLbl: "Cost",
      close: "Close",
      save: "Save",
      profileName: "Profile name",
      driverKind: "Driver",
      endpointOrigin: "Local origin (loopback)",
      modelName: "Model ID",
      animOn: "Animations enabled",
      animOff: "Animations disabled",
      noTasks: "No tasks in this filter.",
      all: "All",
      running: "Running",
      awaiting: "Awaiting approval",
      done: "Done"
    }
  };

  const DEFAULT_PRESETS = [
    {
      id: "qwen3-coder-30b-a3b-q5_k_m",
      display_name: "Qwen3-Coder-30B-A3B-Instruct (Q5_K_M)",
      model: "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M",
      quantization: "Q5_K_M",
      default_origin: "http://127.0.0.1:8080",
      context_window: 65536,
      badge: "MoE 30B · 3B akt. · Koda"
    },
    {
      id: "qwen3.6-35b-a3b",
      display_name: "Qwen3.6-35B-A3B",
      model: "Qwen3.6-35B-A3B",
      quantization: "Q5_K_M",
      default_origin: "http://127.0.0.1:8080",
      context_window: 65536,
      badge: "MoE 35B · 3B akt. · Splošno"
    }
  ];

  const state = {
    lang: "sl",
    view: "overview",
    navCollapsed: false,
    noAnim: false,
    token: null,
    orgId: null,
    userName: "Svit",
    orgName: "Weblj.si",
    roleLabel: "lastnik · admin",
    presets: DEFAULT_PRESETS.slice(),
    selectedWorldNode: "coder",
    activeSessionId: null,
    sessions: [],
    taskFilter: "all",
    tickerIdx: 0,
    sseController: null,
    tpmSeries: [1420, 1890, 2340, 2110, 2980, 3420, 3150, 3890, 4210, 3760, 4520, 4840],
    chatMessages: [
      {
        role: "assistant",
        who: "Manager",
        time: "08:01",
        text: "Živjo! Lokalni modeli Qwen3-Coder-30B-A3B-Instruct (Q5_K_M), Qwen3.6-35B-A3B in Antigravity CLI so pripravljeni. V zgornji vrstici v živo vidiš TPM in tok/s."
      },
      {
        role: "user",
        who: "Svit",
        time: "08:02",
        text: "Preveri hitrost Qwen3-Coder-30B-A3B-Instruct Q5_K_M in poročaj povprečni TPM."
      },
      {
        role: "assistant",
        who: "Manager",
        time: "08:02",
        text: "Qwen3-Coder-30B-A3B-Instruct (Q5_K_M) trenutno dosega ~78 tok/s (~4.680 TPM) z 81 % zadetkov predpomnilnika. Qwen3.6-35B-A3B teče pri ~64 tok/s."
      }
    ],
    profiles: [
      {
        id: "p-qwen3-coder",
        name: "Qwen3 Coder 30B (Q5_K_M)",
        kind: "openai_endpoint",
        model: "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M",
        origin: "http://127.0.0.1:8080",
        status: "ready",
        tps: 78,
        tpm: 2640,
        note: "Lokalni GGUF Q5_K_M · MoE 30B (3B aktivnih parametrov)"
      },
      {
        id: "p-qwen36",
        name: "Qwen3.6 35B A3B",
        kind: "openai_endpoint",
        model: "Qwen3.6-35B-A3B",
        origin: "http://127.0.0.1:8080",
        status: "ready",
        tps: 64,
        tpm: 1480,
        note: "Lokalni MoE 35B (3B aktivnih) · načrtovanje in analiza"
      },
      {
        id: "p-agy",
        name: "Antigravity CLI (agy)",
        kind: "antigravity_cli",
        model: "agy --print --output-format stream-json",
        origin: "sandbox/agy",
        status: "ready",
        tps: 52,
        tpm: 720,
        note: "Izoliran profil · AGY_CONFIG_DIR + HOME sandbox"
      },
      {
        id: "p-codex",
        name: "Codex CLI",
        kind: "codex_cli",
        model: "codex",
        origin: "sandbox/codex",
        status: "ready",
        tps: 48,
        tpm: 0,
        note: "Osebni CLI profil"
      }
    ],
    agents: [
      { id: "manager", name: "Manager", role: "Koordinator", profileId: "p-qwen36", model: "Qwen3.6-35B-A3B", status: "active", x: 50, y: 24, color: "#3D63DD", tps: 64 },
      { id: "coder", name: "Koder", role: "Rust & UI", profileId: "p-qwen3-coder", model: "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M", status: "active", x: 24, y: 66, color: "#14633B", tps: 78 },
      { id: "agy", name: "Antigravity", role: "Pregled & agenti", profileId: "p-agy", model: "antigravity_cli", status: "active", x: 76, y: 66, color: "#7C3AED", tps: 52 }
    ],
    tasks: [
      { id: "t-101", title: "Refaktor mobilnega UI in TPM meritev", agent: "Koder", model: "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M", state: "running", updated: "pravkar" },
      { id: "t-102", title: "Povzetek dnevne porabe in predpomnilnika", agent: "Manager", model: "Qwen3.6-35B-A3B", state: "awaiting_approval", updated: "pred 2 min" },
      { id: "t-103", title: "Varnostni pregled migracije 055", agent: "Antigravity", model: "antigravity_cli", state: "completed", updated: "pred 9 min" }
    ],
    attempts: [
      { id: "a-1", state: "completed", driver_kind: "openai_endpoint", model: "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M", started_at: Math.floor(Date.now() / 1000) - 35, finished_at: Math.floor(Date.now() / 1000) - 21, tokens: { input: 3420, cached_input: 2780, output: 1120 }, cost_eur: null },
      { id: "a-2", state: "completed", driver_kind: "openai_endpoint", model: "Qwen3.6-35B-A3B", started_at: Math.floor(Date.now() / 1000) - 52, finished_at: Math.floor(Date.now() / 1000) - 39, tokens: { input: 2150, cached_input: 1620, output: 840 }, cost_eur: null },
      { id: "a-3", state: "completed", driver_kind: "antigravity_cli", model: "antigravity_cli", started_at: Math.floor(Date.now() / 1000) - 95, finished_at: Math.floor(Date.now() / 1000) - 82, tokens: { input: 1640, cached_input: 910, output: 680 }, cost_eur: null }
    ]
  };

  function tr(key) {
    return (T[state.lang] && T[state.lang][key]) || T.sl[key] || key;
  }

  function esc(str) {
    return String(str == null ? "" : str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function fmtNum(n) {
    return Number(n || 0).toLocaleString(state.lang === "sl" ? "sl-SI" : "en-US");
  }

  function svgIcon(name, size = 20) {
    const d = ICONS[name] || ICONS.bolt;
    return `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${d}"/></svg>`;
  }

  function showToast(msg) {
    const el = document.getElementById("toast");
    if (!el) return;
    el.textContent = msg;
    el.hidden = false;
    clearTimeout(showToast._t);
    showToast._t = setTimeout(() => { el.hidden = true; }, 2800);
  }

  // Compute real TPM, tok/s, totals, and cache hit % from recorded attempts
  function computeMetrics() {
    const now = Math.floor(Date.now() / 1000);
    let recentTokens = 0;
    let totalInput = 0;
    let totalCached = 0;
    let totalOutput = 0;
    let tpsSum = 0;
    let tpsCount = 0;

    for (const a of state.attempts) {
      if (!a.tokens) continue;
      const inp = Number(a.tokens.input || 0);
      const cac = Number(a.tokens.cached_input || 0);
      const out = Number(a.tokens.output || 0);
      totalInput += inp;
      totalCached += cac;
      totalOutput += out;

      const ts = a.finished_at || a.started_at || now;
      if (now - ts <= 300) {
        recentTokens += inp + out;
      }
      if (a.finished_at && a.started_at && a.finished_at > a.started_at && out > 0) {
        tpsSum += out / Math.max(1, a.finished_at - a.started_at);
        tpsCount += 1;
      }
    }

    const latestSeriesTpm = state.tpmSeries[state.tpmSeries.length - 1] || 0;
    const tpm = state.token
      ? Math.round(recentTokens / 5)
      : Math.max(latestSeriesTpm, Math.round(recentTokens / 5));
    const avgTps = tpsCount > 0 ? Math.round(tpsSum / tpsCount) : 0;
    const cachePct = totalInput > 0 ? Math.round((totalCached / totalInput) * 100) : 0;
    return { tpm, avgTps, totalInput, totalCached, totalOutput, total: totalInput + totalOutput, cachePct };
  }

  function updateHeaderMetrics() {
    const m = computeMetrics();
    const tpmEl = document.getElementById("hdr-tpm");
    const tpsEl = document.getElementById("hdr-tps");
    if (tpmEl) tpmEl.textContent = fmtNum(m.tpm);
    if (tpsEl) tpsEl.textContent = `${m.avgTps} tok/s`;

    const authDot = document.getElementById("auth-dot");
    const authLabel = document.getElementById("auth-label");
    if (authDot) authDot.classList.toggle("live", Boolean(state.token));
    if (authLabel) authLabel.textContent = state.token ? tr("connected") : tr("login");
    const langBtn = document.getElementById("btn-lang");
    if (langBtn) langBtn.textContent = state.lang.toUpperCase();
  }

  // API helper (Bearer token only in memory, credentials: "omit")
  async function apiFetch(path, opts = {}) {
    const headers = Object.assign({ Accept: "application/json" }, opts.headers || {});
    if (state.token) headers.Authorization = `Bearer ${state.token}`;
    if (opts.body && !headers["Content-Type"]) headers["Content-Type"] = "application/json";
    const res = await fetch(path, {
      method: opts.method || "GET",
      headers,
      body: opts.body ? JSON.stringify(opts.body) : undefined,
      credentials: "omit"
    });
    const text = await res.text();
    let json = null;
    try { json = text ? JSON.parse(text) : null; } catch (_) {}
    if (!res.ok) {
      const errMsg = (json && json.error) || `HTTP ${res.status}`;
      throw new Error(errMsg);
    }
    return { data: json, headers: res.headers };
  }

  async function refreshFromApi() {
    if (!state.token || !state.orgId) return;
    try {
      const [meRes, profRes, agentRes, taskRes, sessRes, presetRes] = await Promise.all([
        apiFetch(`/v1/orgs/${state.orgId}/auth/me`),
        apiFetch(`/v1/orgs/${state.orgId}/profiles`),
        apiFetch(`/v1/orgs/${state.orgId}/agents`),
        apiFetch(`/v1/orgs/${state.orgId}/tasks`),
        apiFetch(`/v1/orgs/${state.orgId}/sessions`).catch(() => ({ data: [] })),
        apiFetch(`/v1/orgs/${state.orgId}/models/presets`).catch(() => ({ data: DEFAULT_PRESETS }))
      ]);

      if (meRes.data && meRes.data.organization) {
        state.orgName = meRes.data.organization.name || state.orgName;
        const orgEl = document.getElementById("org-name");
        if (orgEl) orgEl.textContent = state.orgName;
      }
      if (meRes.data && meRes.data.actor) {
        state.roleLabel = `${meRes.data.actor.role} · ${meRes.data.actor.scope}`;
        const roleEl = document.getElementById("org-role");
        if (roleEl) roleEl.textContent = state.roleLabel;
      }
      if (Array.isArray(presetRes.data) && presetRes.data.length) {
        state.presets = presetRes.data;
      }

      if (Array.isArray(profRes.data)) {
        const mapped = await Promise.all(profRes.data.map(async (pv) => {
          const p = pv.profile || pv;
          let model = p.kind;
          let origin = p.kind === "openai_endpoint" ? "http://127.0.0.1:8080" : `sandbox/${p.kind}`;
          let endpointRev = 0;
          let status = pv.execution_available ? "ready" : (pv.unavailable_reason || "unknown");
          if (p.kind === "openai_endpoint") {
            try {
              const ep = await apiFetch(`/v1/orgs/${state.orgId}/profiles/${p.id}/endpoint`);
              if (ep.data) {
                model = ep.data.model || model;
                origin = ep.data.origin || origin;
                endpointRev = ep.data.revision || 0;
                status = ep.data.enabled ? "ready" : "disabled";
              }
            } catch (_) {
              status = "unconfigured";
            }
          }
          return {
            id: p.id,
            name: p.name,
            kind: p.kind,
            model,
            origin,
            endpointRev,
            status,
            tps: 0,
            tpm: 0,
            note: pv.unavailable_reason ? `${p.kind} · ${pv.unavailable_reason}` : p.kind
          };
        }));
        state.profiles = mapped;
      }

      if (Array.isArray(agentRes.data)) {
        const coords = [[50, 24], [24, 66], [76, 66], [24, 28], [76, 28]];
        const colors = ["#3D63DD", "#14633B", "#7C3AED", "#B45309", "#0E7490"];
        state.agents = agentRes.data.map((a, idx) => {
          const prof = state.profiles.find((p) => p.id === a.profile_id);
          return {
            id: a.id,
            name: a.name,
            role: a.description || "Agent",
            profileId: a.profile_id,
            model: prof ? prof.model : "profil",
            profileName: prof ? prof.name : "profil",
            status: prof ? prof.status : "active",
            x: coords[idx % coords.length][0],
            y: coords[idx % coords.length][1],
            color: colors[idx % colors.length],
            tps: 0
          };
        });
        if (state.agents.length && !state.agents.some((a) => a.id === state.selectedWorldNode)) {
          state.selectedWorldNode = state.agents[0].id;
        }
      }

      const rawTasks = (taskRes.data && Array.isArray(taskRes.data.tasks)) ? taskRes.data.tasks : [];
      state.tasks = rawTasks.map((t) => {
        const ag = state.agents.find((a) => a.id === t.agent_id);
        const prof = state.profiles.find((p) => p.id === t.profile_id);
        return {
          id: t.id,
          title: `${t.execution_kind || "agent"} · ${String(t.id).slice(0, 8)}`,
          agent: ag ? ag.name : String(t.agent_id || "").slice(0, 8),
          model: prof ? prof.model : String(t.profile_id || "").slice(0, 8),
          state: t.state,
          error: t.error || null,
          updated: t.created_at ? new Date(t.created_at * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : ""
        };
      });

      // Load real chat session & messages
      if (Array.isArray(sessRes.data)) {
        state.sessions = sessRes.data;
        if (!state.activeSessionId && state.sessions.length) {
          state.activeSessionId = state.sessions[0].id;
        }
        if (state.activeSessionId) {
          try {
            const msgRes = await apiFetch(`/v1/orgs/${state.orgId}/sessions/${state.activeSessionId}/messages`);
            if (Array.isArray(msgRes.data)) {
              state.chatMessages = msgRes.data.map((m) => ({
                role: m.role === "user" ? "user" : "assistant",
                who: m.role === "user" ? state.userName : "Agent",
                time: `#${m.id}`,
                text: m.content
              }));
            }
          } catch (_) {}
        } else {
          state.chatMessages = [];
        }
      }

      // Fetch real usage across profiles and compute per-profile TPM & tok/s
      const attempts = [];
      const nowSec = Math.floor(Date.now() / 1000);
      for (const p of state.profiles.slice(0, 8)) {
        try {
          const u = await apiFetch(`/v1/orgs/${state.orgId}/profiles/${p.id}/usage`);
          if (u.data && Array.isArray(u.data.attempts)) {
            let profRecentTok = 0;
            let profTpsSum = 0;
            let profTpsCnt = 0;
            for (const att of u.data.attempts) {
              attempts.push(Object.assign({ model: p.model || p.name }, att));
              if (att.tokens) {
                const ts = att.finished_at || att.started_at || nowSec;
                if (nowSec - ts <= 300) {
                  profRecentTok += Number(att.tokens.input || 0) + Number(att.tokens.output || 0);
                }
                if (att.finished_at && att.started_at && att.finished_at > att.started_at && att.tokens.output > 0) {
                  profTpsSum += att.tokens.output / Math.max(1, att.finished_at - att.started_at);
                  profTpsCnt += 1;
                }
              }
            }
            p.tpm = Math.round(profRecentTok / 5);
            p.tps = profTpsCnt > 0 ? Math.round(profTpsSum / profTpsCnt) : 0;
          }
        } catch (_) {}
      }
      attempts.sort((a, b) => (b.started_at || 0) - (a.started_at || 0));
      state.attempts = attempts;
      for (const a of state.agents) {
        const prof = state.profiles.find((p) => p.id === a.profileId);
        if (prof) a.tps = prof.tps;
      }
      const m = computeMetrics();
      state.tpmSeries = state.tpmSeries.slice(1).concat([m.tpm]);
      render();
    } catch (err) {
      showToast(err.message);
    }
  }

  function startSse() {
    stopSse();
    if (!state.token || !state.orgId) return;
    const controller = new AbortController();
    state.sseController = controller;
    fetch(`/v1/orgs/${state.orgId}/dashboard/events`, {
      headers: { Authorization: `Bearer ${state.token}`, Accept: "text/event-stream" },
      credentials: "omit",
      signal: controller.signal
    }).then(async (res) => {
      if (!res.ok || !res.body) return;
      const reader = res.body.getReader();
      const dec = new TextDecoder();
      let buf = "";
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        buf += dec.decode(value, { stream: true });
        if (buf.includes("dashboard.refresh")) {
          buf = "";
          refreshFromApi();
        }
      }
    }).catch(() => {});
  }

  function stopSse() {
    if (state.sseController) {
      state.sseController.abort();
      state.sseController = null;
    }
  }

  // NAVIGATION RENDERING
  function renderNav() {
    const groups = [
      {
        title: tr("navWork"),
        items: [
          { id: "overview", label: tr("overview"), icon: "home" },
          { id: "chat", label: tr("chat"), icon: "chat" },
          { id: "world", label: tr("world"), icon: "net" },
          { id: "usage", label: tr("usage"), icon: "bars" },
          { id: "tasks", label: tr("tasks"), icon: "tasks", badge: state.tasks.filter((t) => t.state === "awaiting_approval").length }
        ]
      },
      {
        title: tr("navSystem"),
        items: [
          { id: "profiles", label: tr("profiles"), icon: "key" },
          { id: "security", label: tr("security"), icon: "shield" }
        ]
      }
    ];

    const side = document.getElementById("sidebar");
    side.classList.toggle("collapsed", state.navCollapsed);
    side.innerHTML = groups.map((g) => `
      <div>
        <div class="eyebrow navgroup">${esc(g.title)}</div>
        ${g.items.map((it) => `
          <button class="navitem ${state.view === it.id ? "active" : ""}" data-nav="${it.id}" type="button" aria-current="${state.view === it.id ? "page" : "false"}">
            ${svgIcon(it.icon, 19)}
            <span class="navlabel">${esc(it.label)}</span>
            ${it.badge ? `<span class="chip t-warn navlabel navbadge">${it.badge}</span>` : ""}
          </button>
        `).join("")}
      </div>
    `).join("");

    const bottom = document.getElementById("bottom-nav");
    const mobileTabs = [
      { id: "overview", label: tr("overview"), icon: "home" },
      { id: "chat", label: tr("chat"), icon: "chat" },
      { id: "world", label: tr("world"), icon: "net" },
      { id: "usage", label: "TPM", icon: "bars" },
      { id: "more", label: tr("more"), icon: "more" }
    ];
    bottom.innerHTML = mobileTabs.map((it) => {
      const active = state.view === it.id || (it.id === "more" && ["tasks", "profiles", "security"].includes(state.view));
      return `
        <button class="bnav-btn ${active ? "active" : ""}" data-nav="${it.id}" type="button">
          ${svgIcon(it.icon, 20)}
          <span>${esc(it.label)}</span>
        </button>
      `;
    }).join("");
  }

  function renderSparklineSvg(values) {
    const w = 520, h = 132, pad = 12;
    const max = Math.max(100, ...values) * 1.12;
    const step = (w - pad * 2) / Math.max(1, values.length - 1);
    const pts = values.map((v, i) => [pad + i * step, h - pad - (v / max) * (h - pad * 2)]);
    const line = pts.map((p, i) => `${i === 0 ? "M" : "L"}${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
    const area = `${line} L${pts[pts.length - 1][0].toFixed(1)},${h - pad} L${pts[0][0].toFixed(1)},${h - pad} Z`;
    const last = pts[pts.length - 1];
    return `
      <svg class="spark-svg" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" aria-label="TPM graf">
        <defs>
          <linearGradient id="tpmGrad" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="#3D63DD" stop-opacity="0.28"/>
            <stop offset="100%" stop-color="#3D63DD" stop-opacity="0.02"/>
          </linearGradient>
        </defs>
        <path d="${area}" fill="url(#tpmGrad)"/>
        <path d="${line}" fill="none" stroke="#3D63DD" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>
        <circle cx="${last[0].toFixed(1)}" cy="${last[1].toFixed(1)}" r="5" fill="#3D63DD" stroke="#fff" stroke-width="2"/>
      </svg>
    `;
  }

  // VIEWS
  function viewOverview() {
    const m = computeMetrics();
    const awaiting = state.tasks.filter((t) => t.state === "awaiting_approval").length;
    return `
      <div class="page"><div class="page-inner">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
          <div>
            <h1>${esc(tr("greeting"))}, ${esc(state.userName)}</h1>
            <p class="muted">${esc(tr("overviewSub"))}</p>
          </div>
          <span class="chip ${state.token ? "t-ok" : "t-info"}">
            <span class="live-dot ${state.token ? "ok" : ""}"></span>
            ${esc(state.token ? tr("liveBadge") : tr("previewBadge"))}
          </span>
        </div>

        <div class="kpi-grid">
          <div class="card kpi-card rise">
            <span class="eyebrow">${esc(tr("kpiTpm"))}</span>
            <span class="kpi-value" style="color:var(--primary)">${fmtNum(m.tpm)}</span>
            <span class="kpi-sub"><span class="live-dot"></span> ${esc(state.lang === "sl" ? "v živo · drseče okno" : "live · rolling window")}</span>
          </div>
          <div class="card kpi-card rise" style="animation-delay:.05s">
            <span class="eyebrow">${esc(tr("kpiTps"))}</span>
            <span class="kpi-value" style="color:var(--ok-ink)">${m.avgTps} <span style="font-size:15px;font-weight:600">tok/s</span></span>
            <span class="kpi-sub">Qwen3-Coder 30B · Qwen3.6 35B</span>
          </div>
          <div class="card kpi-card rise" style="animation-delay:.1s">
            <span class="eyebrow">${esc(tr("kpiTotal"))}</span>
            <span class="kpi-value">${fmtNum(m.total)}</span>
            <span class="kpi-sub">${esc(tr("inputLbl"))} ${fmtNum(m.totalInput)} · ${esc(tr("outputLbl"))} ${fmtNum(m.totalOutput)}</span>
          </div>
          <div class="card kpi-card rise" style="animation-delay:.15s">
            <span class="eyebrow">${esc(tr("kpiCache"))}</span>
            <span class="kpi-value">${m.cachePct}%</span>
            <span class="kpi-sub">${state.agents.length} ${esc(state.lang === "sl" ? "aktivnih agentov" : "active agents")}</span>
          </div>
        </div>

        <div class="two-col">
          <section class="card chart-wrap rise">
            <div class="chart-head">
              <div>
                <h2>${esc(tr("tpmHistory"))}</h2>
                <p class="muted small">${esc(state.lang === "sl" ? "Vrh:" : "Peak:")} ${fmtNum(Math.max(...state.tpmSeries))} TPM</p>
              </div>
              <button class="btn sm" data-nav="usage" type="button">${esc(tr("usage"))}</button>
            </div>
            ${renderSparklineSvg(state.tpmSeries)}
          </section>

          <section class="card chart-wrap rise">
            <div class="chart-head">
              <h2>${esc(tr("modelThroughput"))}</h2>
              <button class="btn sm" data-nav="profiles" type="button">${esc(tr("profiles"))}</button>
            </div>
            ${state.profiles.slice(0, 4).map((p) => {
              const pct = Math.min(100, Math.max(8, Math.round(((p.tps || 20) / 90) * 100)));
              const cls = p.tps >= 60 ? "ok" : (p.tps >= 40 ? "" : "warn");
              return `
                <div class="bar-row">
                  <div style="display:flex;justify-content:space-between;gap:8px;font-size:13px">
                    <span style="font-weight:600">${esc(p.name)}</span>
                    <span class="num muted">${p.tps ? `${p.tps} tok/s · ${fmtNum(p.tpm)} TPM` : esc(p.kind)}</span>
                  </div>
                  <div class="bar-track"><div class="bar-fill ${cls}" style="width:${pct}%"></div></div>
                </div>
              `;
            }).join("")}
          </section>
        </div>

        <div class="two-col">
          <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px">
            <h2>${esc(tr("attention"))}</h2>
            <div class="kv">
              <span>${esc(state.lang === "sl" ? "Opravila v čakanju na odobritev" : "Tasks awaiting approval")}</span>
              <button class="chip ${awaiting ? "t-warn" : "t-ok"}" data-nav="tasks" type="button" style="border:0">${awaiting}</button>
            </div>
            <div class="kv">
              <span>Qwen3-Coder-30B-A3B-Instruct (Q5_K_M)</span>
              <span class="chip t-ok">${esc(state.lang === "sl" ? "pripravljen" : "ready")}</span>
            </div>
            <div class="kv">
              <span>Qwen3.6-35B-A3B</span>
              <span class="chip t-ok">${esc(state.lang === "sl" ? "pripravljen" : "ready")}</span>
            </div>
          </section>

          <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:10px">
            <h2>${esc(tr("recentActivity"))}</h2>
            ${state.chatMessages.slice(-3).map((msg) => `
              <div style="display:flex;gap:10px;align-items:flex-start">
                <span class="avatar" style="background:${msg.role === "user" ? "#ECEEF1" : "#E6ECFD"};color:${msg.role === "user" ? "#1C2024" : "#2745B8"}">${esc(msg.who.slice(0, 1))}</span>
                <div style="flex:1;min-width:0">
                  <div style="display:flex;justify-content:space-between;font-size:12px"><b>${esc(msg.who)}</b><span class="muted">${esc(msg.time)}</span></div>
                  <p class="muted" style="font-size:13px">${esc(msg.text)}</p>
                </div>
              </div>
            `).join("")}
          </section>
        </div>
      </div></div>
    `;
  }

  function viewChat() {
    const quick = state.lang === "sl"
      ? ["Status TPM in modelov", "Zaženi Qwen3-Coder Q5_K_M", "Povzetek nalog"]
      : ["TPM & model status", "Run Qwen3-Coder Q5_K_M", "Task summary"];
    return `
      <div class="chat-wrap">
        <div class="chat-head">
          <span style="position:relative;display:inline-flex">
            <span class="halo"></span>
            <span class="avatar" style="background:#3D63DD;color:#fff;width:40px;height:40px;font-size:16px">M</span>
          </span>
          <div style="min-width:0;margin-right:auto">
            <h2>${esc(tr("chatTitle"))}</h2>
            <p class="muted small">${esc(tr("chatSub"))}</p>
          </div>
          <span class="chip t-ok">Qwen3.6-35B-A3B</span>
        </div>

        <div id="chat-scroll" class="chat-scroll">
          <div class="chat-feed">
            ${state.chatMessages.map((m) => m.role === "user" ? `
              <div class="msg-user rise"><div class="bubble">${esc(m.text)}</div></div>
            ` : `
              <div class="msg-bot rise">
                <span class="avatar" style="background:#E6ECFD;color:#2745B8">${esc(m.who.slice(0, 1))}</span>
                <div class="bubble">
                  <div style="font-size:12px;font-weight:600;margin-bottom:3px">${esc(m.who)} <span class="muted" style="font-weight:500">· ${esc(m.time)}</span></div>
                  <div>${esc(m.text)}</div>
                </div>
              </div>
            `).join("")}
          </div>
        </div>

        <div class="chat-composer">
          <div class="quick-chips">
            ${quick.map((q) => `<button class="btn sm" type="button" data-quick-prompt="${esc(q)}">${esc(q)}</button>`).join("")}
          </div>
          <form id="chat-form" class="composer-box">
            <textarea id="chat-input" rows="1" placeholder="${esc(tr("chatPlaceholder"))}"></textarea>
            <button class="btn primary icon" type="submit" aria-label="${esc(tr("send"))}" style="border-radius:50%">${svgIcon("send", 18)}</button>
          </form>
        </div>
      </div>
    `;
  }

  function viewWorld() {
    const selected = state.agents.find((a) => a.id === state.selectedWorldNode) || state.agents[0];
    const tickerMsgs = [
      "Koder (Qwen3-Coder-30B-A3B-Instruct Q5_K_M) → 78 tok/s · generira kodo",
      "Manager (Qwen3.6-35B-A3B) → razdeljuje naloge med agente",
      "Antigravity CLI (agy) → preverja varnostne teste v sandboxu"
    ];
    const ticker = tickerMsgs[state.tickerIdx % tickerMsgs.length];
    const hub = state.agents[0];
    return `
      <div class="page"><div class="page-inner">
        <div>
          <h1>${esc(tr("worldTitle"))}</h1>
          <p class="muted">${esc(tr("worldSub"))}</p>
        </div>

        <div class="world-stage">
          <div class="world-ticker">
            <span class="live-dot"></span>
            <span>${esc(ticker)}</span>
          </div>

          <svg class="world-svg" viewBox="0 0 100 100" preserveAspectRatio="none">
            ${state.agents.slice(1).map((a) => `
              <line x1="${hub.x}" y1="${hub.y}" x2="${a.x}" y2="${a.y}" stroke="#3D63DD" stroke-width="0.65" stroke-opacity="0.5" class="flow-line"/>
            `).join("")}
          </svg>

          ${state.agents.map((a) => `
            <button class="world-node ${selected && selected.id === a.id ? "active" : ""}" data-world-node="${esc(a.id)}" type="button" style="left:${a.x}%;top:${a.y}%">
              <span style="position:relative;display:inline-flex">
                <span class="halo" style="border-color:${esc(a.color)}"></span>
                <span class="avatar" style="background:${esc(a.color)};color:#fff">${esc(a.name.slice(0, 1))}</span>
              </span>
              <span style="min-width:0">
                <span style="display:block;font-weight:700">${esc(a.name)}</span>
                <span class="muted small" style="display:block">${esc(a.role)}${a.tps ? ` · ${a.tps} tok/s` : ""}</span>
              </span>
            </button>
          `).join("")}
        </div>

        ${selected ? `
          <section class="card rise" style="padding:18px;display:flex;flex-direction:column;gap:8px">
            <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap">
              <div style="display:flex;align-items:center;gap:10px">
                <span class="avatar" style="background:${esc(selected.color)};color:#fff">${esc(selected.name.slice(0, 1))}</span>
                <div><h2>${esc(selected.name)}</h2><p class="muted small">${esc(selected.role)}</p></div>
              </div>
              <span class="chip t-ok">${selected.tps ? `${selected.tps} tok/s` : "aktiven"}</span>
            </div>
            <div class="kv"><span class="muted">${esc(tr("driverLbl"))}</span><span class="mono">${esc(selected.model)}</span></div>
            <div class="kv"><span class="muted">${esc(tr("stateLbl"))}</span><span class="chip t-info">${esc(selected.status)}</span></div>
            ${state.profiles.length ? `
              <form id="rebind-form" data-agent-id="${esc(selected.id)}" style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;margin-top:6px">
                <select id="rebind-profile" class="input" style="flex:1;min-width:200px">
                  ${state.profiles.map((p) => `<option value="${esc(p.id)}" ${p.id === selected.profileId ? "selected" : ""}>${esc(p.name)} (${esc(p.model)})</option>`).join("")}
                </select>
                <button class="btn primary sm" type="submit">${esc(state.lang === "sl" ? "Zamenjaj profil" : "Switch profile")}</button>
              </form>
            ` : ""}
          </section>
        ` : ""}
      </div></div>
    `;
  }

  function viewUsage() {
    const m = computeMetrics();
    return `
      <div class="page"><div class="page-inner">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
          <div>
            <h1>${esc(tr("usageTitle"))}</h1>
            <p class="muted">${esc(tr("usageSub"))}</p>
          </div>
          <button id="btn-refresh-usage" class="btn sm" type="button">${svgIcon("refresh", 16)} ${esc(state.lang === "sl" ? "Osveži" : "Refresh")}</button>
        </div>

        <div class="kpi-grid">
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("kpiTpm"))}</span><span class="kpi-value" style="color:var(--primary)">${fmtNum(m.tpm)}</span><span class="kpi-sub">tokens / min</span></div>
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("kpiTps"))}</span><span class="kpi-value" style="color:var(--ok-ink)">${m.avgTps} tok/s</span><span class="kpi-sub">${esc(tr("outputLbl"))}</span></div>
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("inputLbl"))} / ${esc(tr("outputLbl"))}</span><span class="kpi-value">${fmtNum(m.totalInput)}</span><span class="kpi-sub">${esc(tr("outputLbl"))}: ${fmtNum(m.totalOutput)}</span></div>
          <div class="card kpi-card"><span class="eyebrow">${esc(tr("cachedLbl"))}</span><span class="kpi-value">${m.cachePct}%</span><span class="kpi-sub">${fmtNum(m.totalCached)} žetonov</span></div>
        </div>

        <div class="card" style="padding:12px 16px;background:#F6F8FF;border-color:#D6DFFB;font-size:13px">${esc(tr("usageNotice"))}</div>

        <section class="card chart-wrap">
          <div class="chart-head"><h2>${esc(tr("tpmHistory"))}</h2><span class="chip t-info num">${fmtNum(m.tpm)} TPM</span></div>
          ${renderSparklineSvg(state.tpmSeries)}
        </section>

        <div class="card usage-table-wrap" style="overflow:auto">
          <table class="usage-table">
            <thead>
              <tr>
                <th>${esc(tr("stateLbl"))}</th>
                <th>${esc(tr("driverLbl"))}</th>
                <th>${esc(tr("inputLbl"))} · ${esc(tr("cachedLbl"))} · ${esc(tr("outputLbl"))}</th>
                <th>${esc(tr("speedLbl"))}</th>
                <th>${esc(tr("costLbl"))}</th>
              </tr>
            </thead>
            <tbody>
              ${state.attempts.map((a) => {
                const dur = a.finished_at && a.started_at ? Math.max(1, a.finished_at - a.started_at) : 0;
                const tps = dur && a.tokens ? Math.round((a.tokens.output || 0) / dur) : 0;
                const tokStr = a.tokens
                  ? `${fmtNum(a.tokens.input)} · ${fmtNum(a.tokens.cached_input)} · ${fmtNum(a.tokens.output)}`
                  : tr("unknown");
                return `
                  <tr>
                    <td><span class="chip ${a.state === "completed" ? "t-ok" : "t-warn"}">${esc(a.state)}</span></td>
                    <td><b>${esc(a.model || a.driver_kind)}</b><div class="muted small">${esc(a.driver_kind)}</div></td>
                    <td class="num">${esc(tokStr)}</td>
                    <td class="num">${tps ? `${tps} tok/s` : esc(tr("unknown"))}</td>
                    <td class="muted">${a.cost_eur ? `${esc(a.cost_eur)} €` : esc(tr("unknown"))}</td>
                  </tr>
                `;
              }).join("")}
            </tbody>
          </table>
        </div>

        <div class="usage-cards">
          ${state.attempts.map((a) => {
            const dur = a.finished_at && a.started_at ? Math.max(1, a.finished_at - a.started_at) : 0;
            const tps = dur && a.tokens ? Math.round((a.tokens.output || 0) / dur) : 0;
            return `
              <div class="card" style="padding:14px;display:flex;flex-direction:column;gap:6px">
                <div style="display:flex;justify-content:space-between;align-items:center;gap:8px">
                  <b>${esc(a.model || a.driver_kind)}</b>
                  <span class="chip ${a.state === "completed" ? "t-ok" : "t-warn"}">${esc(a.state)}</span>
                </div>
                <div class="kv"><span class="muted">${esc(tr("speedLbl"))}</span><span class="num" style="font-weight:700;color:var(--ok-ink)">${tps ? `${tps} tok/s` : esc(tr("unknown"))}</span></div>
                <div class="kv"><span class="muted">${esc(tr("inputLbl"))} / ${esc(tr("outputLbl"))}</span><span class="num">${a.tokens ? `${fmtNum(a.tokens.input)} / ${fmtNum(a.tokens.output)}` : esc(tr("unknown"))}</span></div>
                <div class="kv"><span class="muted">${esc(tr("costLbl"))}</span><span class="muted">${a.cost_eur ? `${esc(a.cost_eur)} €` : esc(tr("unknown"))}</span></div>
              </div>
            `;
          }).join("")}
        </div>
      </div></div>
    `;
  }

  function viewProfiles() {
    return `
      <div class="page"><div class="page-inner">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
          <div>
            <h1>${esc(tr("profilesTitle"))}</h1>
            <p class="muted">${esc(tr("profilesSub"))}</p>
          </div>
          <button class="btn primary" data-open-profile-modal="" type="button">${svgIcon("plus", 18)} ${esc(tr("newProfile"))}</button>
        </div>

        <section class="card" style="padding:18px;display:flex;flex-direction:column;gap:12px;background:#F9FAFF;border-color:#D6DFFB">
          <div class="eyebrow">${esc(tr("quickPresets"))}</div>
          <div class="model-grid">
            ${state.presets.map((pr) => `
              <div class="card" style="padding:16px;display:flex;flex-direction:column;gap:8px">
                <div style="display:flex;justify-content:space-between;align-items:flex-start;gap:8px">
                  <h3 style="word-break:break-word">${esc(pr.display_name)}</h3>
                  <span class="chip t-info">${esc(pr.quantization)}</span>
                </div>
                <div class="mono muted">${esc(pr.model)}</div>
                <div class="small muted">${esc(pr.default_origin)} · ${fmtNum(pr.context_window)} ctx</div>
                <div style="margin-top:4px">
                  <button class="btn primary sm" data-open-profile-modal="${esc(pr.id)}" type="button">${svgIcon("bolt", 15)} ${esc(tr("usePreset"))}</button>
                </div>
              </div>
            `).join("")}
          </div>
        </section>

        <div class="model-grid">
          ${state.profiles.map((p) => `
            <section class="card rise" style="padding:18px;display:flex;flex-direction:column;gap:10px">
              <div style="display:flex;justify-content:space-between;align-items:flex-start;gap:10px">
                <div><h2>${esc(p.name)}</h2><p class="muted small">${esc(p.kind)}</p></div>
                <span class="chip t-ok">${svgIcon("check", 14)} ${esc(p.status)}</span>
              </div>
              <div class="kv"><span class="muted">${esc(tr("modelName"))}</span><span class="mono" style="text-align:right;word-break:break-all">${esc(p.model)}</span></div>
              <div class="kv"><span class="muted">Endpoint / Sandbox</span><span class="mono">${esc(p.origin)}</span></div>
              ${p.tps ? `<div class="kv"><span class="muted">${esc(tr("speedLbl"))}</span><span class="num" style="font-weight:700;color:var(--ok-ink)">${p.tps} tok/s · ${fmtNum(p.tpm)} TPM</span></div>` : ""}
              <p class="muted small">${esc(p.note)}</p>
              ${state.token ? `<div><button class="btn sm" data-check-runtime="${esc(p.id)}" type="button">${svgIcon("refresh", 14)} ${esc(state.lang === "sl" ? "Preveri stanje" : "Check runtime")}</button></div>` : ""}
            </section>
          `).join("")}
        </div>
      </div></div>
    `;
  }

  function viewTasks() {
    const filters = [
      { id: "all", label: tr("all") },
      { id: "running", label: tr("running") },
      { id: "awaiting_approval", label: tr("awaiting") },
      { id: "completed", label: tr("done") }
    ];
    const list = state.taskFilter === "all" ? state.tasks : state.tasks.filter((t) => t.state === state.taskFilter);
    return `
      <div class="page"><div class="page-inner">
        <div>
          <h1>${esc(tr("tasksTitle"))}</h1>
          <p class="muted">${esc(tr("tasksSub"))}</p>
        </div>
        <div style="display:flex;gap:8px;flex-wrap:wrap">
          ${filters.map((f) => `
            <button class="btn sm ${state.taskFilter === f.id ? "primary" : ""}" data-task-filter="${f.id}" type="button">${esc(f.label)}</button>
          `).join("")}
        </div>
        <div style="display:flex;flex-direction:column;gap:10px">
          ${list.length ? list.map((t) => `
            <div class="card rise" style="padding:15px 16px;display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
              <div style="min-width:0;flex:1">
                <div style="font-weight:600">${esc(t.title)}</div>
                <div class="muted small">${esc(t.agent)} · <span class="mono">${esc(t.model)}</span> · ${esc(t.updated)}</div>
              </div>
              <div style="display:flex;align-items:center;gap:8px">
                <span class="chip ${t.state === "completed" ? "t-ok" : t.state === "awaiting_approval" ? "t-warn" : "t-info"}">${esc(t.state)}</span>
                ${t.state === "awaiting_approval" ? `<button class="btn primary sm" data-approve-task="${esc(t.id)}" type="button">${esc(tr("approve"))}</button>` : ""}
              </div>
            </div>
          `).join("") : `<div class="card" style="padding:20px"><p class="muted">${esc(tr("noTasks"))}</p></div>`}
        </div>
      </div></div>
    `;
  }

  function viewSecurity() {
    return `
      <div class="page"><div class="page-inner" style="max-width:680px">
        <div>
          <h1>${esc(tr("securityTitle"))}</h1>
          <p class="muted">${esc(tr("securitySub"))}</p>
        </div>
        <section class="card" style="padding:20px;display:flex;flex-direction:column;gap:14px">
          ${state.token ? `
            <div class="kv"><span class="muted">${esc(tr("stateLbl"))}</span><span class="chip t-ok">${esc(tr("liveBadge"))}</span></div>
            <div class="kv"><span class="muted">Organizacija</span><span class="mono">${esc(state.orgId)}</span></div>
            <div><button id="btn-logout" class="btn" type="button">${esc(tr("logout"))}</button></div>
          ` : `
            <form id="login-form" style="display:flex;flex-direction:column;gap:12px">
              <div><label class="eyebrow" for="f-user">${esc(tr("username"))}</label><input id="f-user" class="input" autocomplete="username" required placeholder="owner"></div>
              <div><label class="eyebrow" for="f-pass">${esc(tr("password"))}</label><input id="f-pass" class="input" type="password" autocomplete="current-password" required></div>
              <div><label class="eyebrow" for="f-mfa">${esc(tr("mfaCode"))}</label><input id="f-mfa" class="input" inputmode="numeric" placeholder="123456"></div>
              <div><button class="btn primary" type="submit">${esc(tr("connectApi"))}</button></div>
            </form>
          `}
        </section>
      </div></div>
    `;
  }

  // MODALS (More sheet on mobile, New Profile / Qwen3 preset modal)
  function openModal(html) {
    const root = document.getElementById("modal-root");
    root.innerHTML = `<div class="modal-dialog" role="dialog" aria-modal="true">${html}</div>`;
    root.hidden = false;
  }

  function closeModal() {
    const root = document.getElementById("modal-root");
    root.hidden = true;
    root.innerHTML = "";
  }

  function openMoreSheet() {
    openModal(`
      <div class="modal-head"><h2>${esc(tr("more"))}</h2><button class="btn ghost icon" data-close-modal type="button">${svgIcon("x", 18)}</button></div>
      <div class="modal-body">
        <button class="btn" data-nav="tasks" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("tasks", 18)} ${esc(tr("tasks"))}</button>
        <button class="btn" data-nav="profiles" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("key", 18)} ${esc(tr("profiles"))}</button>
        <button class="btn" data-nav="security" data-close-modal type="button" style="justify-content:flex-start">${svgIcon("shield", 18)} ${esc(tr("security"))}</button>
      </div>
    `);
  }

  function openProfileModal(presetId) {
    const preset = state.presets.find((p) => p.id === presetId);
    const defaultName = preset ? preset.display_name : "";
    const defaultKind = preset ? "openai_endpoint" : "openai_endpoint";
    const defaultOrigin = preset ? preset.default_origin : "http://127.0.0.1:8080";
    const defaultModel = preset ? preset.model : "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M";
    openModal(`
      <div class="modal-head">
        <h2>${esc(tr("newProfile"))}</h2>
        <button class="btn ghost icon" data-close-modal type="button">${svgIcon("x", 18)}</button>
      </div>
      <form id="profile-form" class="modal-body">
        <div>
          <label class="eyebrow" for="pf-name">${esc(tr("profileName"))}</label>
          <input id="pf-name" class="input" required value="${esc(defaultName)}" placeholder="Qwen3 Coder Local">
        </div>
        <div>
          <label class="eyebrow" for="pf-kind">${esc(tr("driverKind"))}</label>
          <select id="pf-kind" class="input">
            <option value="openai_endpoint" ${defaultKind === "openai_endpoint" ? "selected" : ""}>openai_endpoint (Qwen3 / llama.cpp / Ollama / vLLM)</option>
            <option value="antigravity_cli">antigravity_cli (Antigravity agy)</option>
            <option value="codex_cli">codex_cli (Codex CLI)</option>
            <option value="claude_cli">claude_cli (Claude CLI)</option>
          </select>
        </div>
        <div id="pf-endpoint-fields">
          <div style="margin-bottom:10px">
            <label class="eyebrow" for="pf-origin">${esc(tr("endpointOrigin"))}</label>
            <input id="pf-origin" class="input mono" value="${esc(defaultOrigin)}" placeholder="http://127.0.0.1:8080">
          </div>
          <div>
            <label class="eyebrow" for="pf-model">${esc(tr("modelName"))}</label>
            <input id="pf-model" class="input mono" value="${esc(defaultModel)}" placeholder="Qwen3-Coder-30B-A3B-Instruct-Q5_K_M">
          </div>
        </div>
        <div class="modal-foot" style="padding:10px 0 0;border-top:0">
          <button class="btn ghost" data-close-modal type="button">${esc(tr("close"))}</button>
          <button class="btn primary" type="submit">${esc(tr("save"))}</button>
        </div>
      </form>
    `);
  }

  function render() {
    document.getElementById("app").classList.toggle("noanim", state.noAnim);
    updateHeaderMetrics();
    renderNav();
    const main = document.getElementById("main");
    if (state.view === "chat") main.innerHTML = viewChat();
    else if (state.view === "world") main.innerHTML = viewWorld();
    else if (state.view === "usage") main.innerHTML = viewUsage();
    else if (state.view === "profiles") main.innerHTML = viewProfiles();
    else if (state.view === "tasks") main.innerHTML = viewTasks();
    else if (state.view === "security") main.innerHTML = viewSecurity();
    else main.innerHTML = viewOverview();

    if (state.view === "chat") {
      const sc = document.getElementById("chat-scroll");
      if (sc) sc.scrollTop = sc.scrollHeight;
    }
  }

  // EVENT DELEGATION
  document.addEventListener("click", async (e) => {
    const navBtn = e.target.closest("[data-nav]");
    if (navBtn) {
      const target = navBtn.getAttribute("data-nav");
      if (target === "more") {
        openMoreSheet();
        return;
      }
      if (navBtn.hasAttribute("data-close-modal")) closeModal();
      state.view = target;
      render();
      return;
    }
    if (e.target.closest("[data-close-modal]") || e.target.id === "modal-root") {
      closeModal();
      return;
    }
    const worldNode = e.target.closest("[data-world-node]");
    if (worldNode) {
      state.selectedWorldNode = worldNode.getAttribute("data-world-node");
      render();
      return;
    }
    const quick = e.target.closest("[data-quick-prompt]");
    if (quick) {
      const input = document.getElementById("chat-input");
      if (input) {
        input.value = quick.getAttribute("data-quick-prompt");
        input.focus();
      }
      return;
    }
    const filterBtn = e.target.closest("[data-task-filter]");
    if (filterBtn) {
      state.taskFilter = filterBtn.getAttribute("data-task-filter");
      render();
      return;
    }
    const approveBtn = e.target.closest("[data-approve-task]");
    if (approveBtn) {
      const id = approveBtn.getAttribute("data-approve-task");
      if (state.token && state.orgId) {
        try {
          await apiFetch(`/v1/orgs/${state.orgId}/tasks/${id}/approve`, { method: "POST" });
          showToast(state.lang === "sl" ? "Naloga odobrena" : "Task approved");
          refreshFromApi();
        } catch (err) {
          showToast(err.message);
        }
      } else {
        const t = state.tasks.find((x) => x.id === id);
        if (t) t.state = "running";
        showToast(state.lang === "sl" ? "Naloga odobrena (predogled)" : "Task approved (preview)");
        render();
      }
      return;
    }
    const profBtn = e.target.closest("[data-open-profile-modal]");
    if (profBtn) {
      openProfileModal(profBtn.getAttribute("data-open-profile-modal"));
      return;
    }
    const rtBtn = e.target.closest("[data-check-runtime]");
    if (rtBtn && state.token && state.orgId) {
      const pid = rtBtn.getAttribute("data-check-runtime");
      try {
        const rt = await apiFetch(`/v1/orgs/${state.orgId}/profiles/${pid}/runtime`);
        const prof = state.profiles.find((p) => p.id === pid);
        if (prof && rt.data) {
          prof.status = rt.data.execution_available ? "ready" : (rt.data.unavailable_reason || "unavailable");
          prof.note = `${prof.kind} · logged_in=${rt.data.logged_in == null ? "unknown" : rt.data.logged_in}`;
        }
        showToast(rt.data && rt.data.execution_available ? "Izvajanje na voljo" : (rt.data && rt.data.unavailable_reason) || "Ni na voljo");
        render();
      } catch (err) {
        showToast(err.message);
      }
      return;
    }
    if (e.target.closest("#btn-nav-toggle")) {
      state.navCollapsed = !state.navCollapsed;
      renderNav();
      return;
    }
    if (e.target.closest("#btn-tpm-pill")) {
      state.view = "usage";
      render();
      return;
    }
    if (e.target.closest("#btn-anim-toggle")) {
      state.noAnim = !state.noAnim;
      showToast(state.noAnim ? tr("animOff") : tr("animOn"));
      render();
      return;
    }
    if (e.target.closest("#btn-lang")) {
      state.lang = state.lang === "sl" ? "en" : "sl";
      document.documentElement.lang = state.lang;
      render();
      return;
    }
    if (e.target.closest("#btn-auth")) {
      state.view = "security";
      render();
      return;
    }
    if (e.target.closest("#btn-refresh-usage")) {
      if (state.token) refreshFromApi();
      else {
        showToast(state.lang === "sl" ? "Osveženo" : "Refreshed");
        render();
      }
      return;
    }
    if (e.target.closest("#btn-logout")) {
      if (state.token && state.orgId) {
        apiFetch(`/v1/orgs/${state.orgId}/auth/logout`, { method: "POST" }).catch(() => {});
      }
      stopSse();
      state.token = null;
      state.orgId = null;
      showToast(state.lang === "sl" ? "Odjavljeno" : "Signed out");
      render();
    }
  });

  document.addEventListener("change", (e) => {
    if (e.target && e.target.id === "pf-kind") {
      const box = document.getElementById("pf-endpoint-fields");
      if (box) box.style.display = e.target.value === "openai_endpoint" ? "block" : "none";
    }
  });

  document.addEventListener("submit", async (e) => {
    if (e.target.id === "chat-form") {
      e.preventDefault();
      const input = document.getElementById("chat-input");
      const text = (input.value || "").trim();
      if (!text) return;
      input.value = "";
      const nowStr = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
      state.chatMessages.push({ role: "user", who: state.userName, time: nowStr, text });
      render();

      if (state.token && state.orgId) {
        try {
          if (!state.activeSessionId) {
            const createdSess = await apiFetch(`/v1/orgs/${state.orgId}/sessions`, {
              method: "POST",
              body: {
                title: "Glavni chat",
                agent_id: state.agents[0] ? state.agents[0].id : null,
                shared: false
              }
            });
            state.activeSessionId = createdSess.data.id;
          }
          await apiFetch(`/v1/orgs/${state.orgId}/sessions/${state.activeSessionId}/messages`, {
            method: "POST",
            headers: { "Idempotency-Key": `ui-${Date.now()}-${Math.random().toString(36).slice(2, 8)}` },
            body: { content: text, approval: false, deferrable: false }
          });
          showToast(state.lang === "sl" ? "Sporočilo poslano v sejo" : "Message sent to session");
          await refreshFromApi();
        } catch (err) {
          showToast(err.message);
        }
      } else {
        setTimeout(() => {
          state.chatMessages.push({
            role: "assistant",
            who: "Manager",
            time: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
            text: state.lang === "sl"
              ? `Prejeto: "${text}". (Predogledni način — prijavi se pod Varnost za živo izvajanje na strežniku.)`
              : `Received: "${text}". (Preview mode — sign in under Security for live execution.)`
          });
          render();
        }, 420);
      }
      return;
    }

    if (e.target.id === "login-form") {
      e.preventDefault();
      const username = document.getElementById("f-user").value.trim();
      const password = document.getElementById("f-pass").value;
      const code = document.getElementById("f-mfa").value.trim();
      try {
        const body = code ? { username, password, code } : { username, password };
        const res = await apiFetch("/v1/auth/login", { method: "POST", body });
        state.token = res.data.token;
        state.orgId = res.headers.get("x-organization-id");
        state.userName = username;
        state.activeSessionId = null;
        showToast(state.lang === "sl" ? "Uspešna prijava" : "Signed in");
        state.view = "overview";
        await refreshFromApi();
        startSse();
      } catch (err) {
        showToast(err.message);
      }
      return;
    }

    if (e.target.id === "rebind-form") {
      e.preventDefault();
      const agentId = e.target.getAttribute("data-agent-id");
      const profileId = document.getElementById("rebind-profile").value;
      if (state.token && state.orgId) {
        try {
          await apiFetch(`/v1/orgs/${state.orgId}/agents/${agentId}/profile`, {
            method: "POST",
            body: { profile_id: profileId }
          });
          showToast(state.lang === "sl" ? "Profil agenta posodobljen" : "Agent profile updated");
          await refreshFromApi();
        } catch (err) {
          showToast(err.message);
        }
      } else {
        const ag = state.agents.find((a) => a.id === agentId);
        const pf = state.profiles.find((p) => p.id === profileId);
        if (ag && pf) { ag.profileId = pf.id; ag.model = pf.model; }
        showToast(state.lang === "sl" ? "Profil zamenjan (predogled)" : "Profile switched (preview)");
        render();
      }
      return;
    }

    if (e.target.id === "profile-form") {
      e.preventDefault();
      const name = document.getElementById("pf-name").value.trim();
      const kind = document.getElementById("pf-kind").value;
      const origin = (document.getElementById("pf-origin").value || "").trim();
      const model = (document.getElementById("pf-model").value || "").trim();
      if (!name) return;

      if (state.token && state.orgId) {
        try {
          const created = await apiFetch(`/v1/orgs/${state.orgId}/profiles`, {
            method: "POST",
            body: { name, kind, subscription_opt_in: false }
          });
          const profileId = created.data && created.data.profile ? created.data.profile.id : (created.data && created.data.id);
          if (kind === "openai_endpoint" && profileId) {
            await apiFetch(`/v1/orgs/${state.orgId}/profiles/${profileId}/endpoint`, {
              method: "PUT",
              body: {
                origin,
                model,
                source: "local",
                api_key: null,
                api_key_opt_in: false,
                enabled: true,
                expected_revision: 0
              }
            });
          }
          closeModal();
          showToast(state.lang === "sl" ? "Profil shranjen" : "Profile saved");
          await refreshFromApi();
        } catch (err) {
          showToast(err.message);
        }
      } else {
        state.profiles.unshift({
          id: `p-${Date.now()}`,
          name,
          kind,
          model: kind === "openai_endpoint" ? model : kind,
          origin: kind === "openai_endpoint" ? origin : `sandbox/${kind}`,
          status: "ready",
          tps: kind === "openai_endpoint" ? 72 : 50,
          tpm: kind === "openai_endpoint" ? 1850 : 620,
          note: state.lang === "sl" ? "Dodano v predogledu" : "Added in preview"
        });
        closeModal();
        showToast(state.lang === "sl" ? "Profil dodan (predogled)" : "Profile added (preview)");
        render();
      }
    }
  });

  // Live animation ticker for preview TPM & World activity
  setInterval(() => {
    state.tickerIdx += 1;
    if (!state.token) {
      const last = state.tpmSeries[state.tpmSeries.length - 1] || 4200;
      const delta = Math.round((Math.random() - 0.46) * 380);
      const next = Math.max(1200, Math.min(6800, last + delta));
      state.tpmSeries = state.tpmSeries.slice(1).concat([next]);
      updateHeaderMetrics();
      if (state.view === "world") render();
    }
  }, 4500);

  render();
})();
