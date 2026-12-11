import { ACTION_NAMES, CATEGORIES, KEYS, MOUSE_KEYS, comboName, keyName } from "./keys.js";

const TOKEN = document.querySelector('meta[name="token"]').content;
const $ = id => document.getElementById(id);
const copy = value => JSON.parse(JSON.stringify(value));
const stable = value => JSON.stringify(value, (_, v) =>
  v && typeof v === "object" && !Array.isArray(v)
    ? Object.fromEntries(Object.keys(v).sort().map(k => [k, v[k]])) : v);
const esc = text => String(text).replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);

const BUTTONS = ["Clique esquerdo", "Clique direito", "Clique do scroll", "Lateral da frente", "Lateral de trás", "Botão DPI"];
const BUTTON_VIEW = ["front", "front", "front", "side", "side", "under"];
const SECTIONS = [
  ["buttons", "Botões", '<rect x="6" y="2.5" width="12" height="19" rx="6"/><path d="M12 2.5v7M6 9.5h12"/>'],
  ["dpi", "DPI", '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="3"/><path d="M12 1.5v4M12 18.5v4M1.5 12h4M18.5 12h4"/>'],
  ["perf", "Desempenho", '<path d="M13 2 4 14h7l-1 8 9-12h-7z"/>'],
  ["power", "Energia", '<rect x="2.5" y="7" width="16" height="10" rx="3"/><path d="M21.5 10.5v3M6 10.5v3M9.5 10.5v3"/>'],
  ["macros", "Macros", '<circle cx="12" cy="12" r="8.5"/><path d="m10 8.5 5.5 3.500L10 15.500z"/>'],
  ["settings", "Perfis e ajustes", '<path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2.300"/><circle cx="8" cy="17" r="2.300"/>'],
];
const PRESETS = {
  Competitivo: { polling: 1000, debounce: 4, sleep: 15, deep_sleep: 30 },
  "Dia a dia": { polling: 500, debounce: 8, sleep: 5, deep_sleep: 15 },
  Economia: { polling: 125, debounce: 10, sleep: 1, deep_sleep: 5 },
};
const MACRO_BYTES = 98;

let server = null;   // last state from the app
let draft = null;    // settings being edited
let section = "buttons";
let selected = null; // button index
let category = null; // function tab of the selected button
let macroId = null;
let scene = null;
let busy = false;
let recording = null;

// ------------------------------------------------------------------ server

async function api(path, body) {
  const response = await fetch(path, {
    method: body === undefined ? "GET" : "POST",
    headers: { "X-Token": TOKEN },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await response.json();
  if (!response.ok) throw new Error(data.error || response.status);
  return data;
}

const dirty = () => !!draft && stable(draft) !== stable(server.applied);

function load(state) {
  server = state;
  draft = copy(state.settings);
  macroId = draft.macros[0]?.id ?? null;
}

async function refresh() {
  try {
    const state = await api("/api/state");
    if (!draft) {
      load(state);
      scene?.setFinish(server.color);
      renderAll();
    } else {
      Object.assign(server, { plugged: state.plugged, awake: state.awake, battery: state.battery });
    }
    renderDevice();
    renderBar();
  } catch {
    $("dot").className = "";
    $("status").textContent = "App fechado, abra de novo";
  }
}

// ------------------------------------------------------------------ small ui

let toastTimer;
function toast(text, kind = "") {
  $("toast").textContent = text;
  $("toast").className = "show " + kind;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => ($("toast").className = kind), 3400);
}

/** Small modal. Resolves to the typed text (or true) on OK, null on cancel. */
function ask(text, value) {
  $("modalText").textContent = text;
  $("modalInput").hidden = value === undefined;
  $("modalInput").value = value ?? "";
  $("modal").returnValue = "cancel";
  $("modal").showModal();
  return new Promise(resolve => {
    $("modal").onclose = () => resolve(
      $("modal").returnValue !== "ok" ? null : value === undefined ? true : $("modalInput").value.trim() || null);
  });
}

function html(markup) {
  const t = document.createElement("template");
  t.innerHTML = markup.trim();
  return t.content;
}

function fillRange(input) {
  const p = (input.value - input.min) / (input.max - input.min);
  input.style.setProperty("--p", `calc(${p * 100}% + ${(0.5 - p) * 18}px)`);
}

// ------------------------------------------------------------------ chrome

function renderNav() {
  $("nav").innerHTML = SECTIONS.map(([id, name, icon]) =>
    `<button data-id="${id}" class="${id === section ? "on" : ""}" title="${name}"><svg viewBox="0 0 24 24">${icon}</svg>${name}</button>`).join("");
}
$("nav").onclick = e => {
  const button = e.target.closest("button");
  if (button) go(button.dataset.id);
};

function go(id) {
  stopRecording();
  section = id;
  selected = null;
  scene?.select(null);
  scene?.turnOver(false);
  scene?.setView(id);
  renderAll();
}

function renderDevice() {
  if (!server) return;
  $("dot").className = server.awake ? "on" : server.plugged ? "idle" : "";
  $("status").textContent = server.awake ? "Conectado" : server.plugged ? "Mouse dormindo" : "Receptor desconectado";
  const b = server.battery;
  $("pct").textContent = b == null ? "–" : `${b}%`;
  $("level").style.width = `${b ?? 0}%`;
  $("level").style.background = b > 40 ? "var(--green)" : b > 15 ? "var(--orange)" : "var(--red)";
  $("profileName").textContent = "Perfil: " + server.profiles[server.active];
}

function renderBar() {
  $("applybar").hidden = !dirty();
  $("apply").disabled = busy || !server?.plugged;
  $("discard").disabled = busy || !server?.applied;
  $("applyText").textContent = busy ? "Enviando para o mouse…"
    : server?.plugged ? "Alterações ainda não estão no mouse" : "Conecte o receptor para aplicar";
}

function problem() {
  if (!draft.buttons.some(b => b.action === "left")) return "Um dos botões precisa continuar como clique esquerdo.";
  for (const b of draft.buttons) {
    if (b.action !== "macro") continue;
    const macro = draft.macros.find(m => m.id === b.macro);
    if (!macro?.events.length) return "Tem um botão usando uma macro vazia. Grave algo nela primeiro.";
    if (macroBytes(macro) > MACRO_BYTES) return `A macro "${macro.name}" está grande demais.`;
  }
  return null;
}

$("apply").onclick = async () => {
  const error = problem();
  if (error) return toast(error, "err");
  busy = true;
  renderBar();
  const sending = copy(draft);
  try {
    const result = await api("/api/apply", { settings: sending });
    server.settings = sending;
    if (result.ok) {
      server.applied = sending;
      toast("O mouse confirmou. Tudo aplicado.", "ok");
    } else {
      toast("O mouse não respondeu. Mexa nele para acordar e tente de novo.", "err");
    }
  } catch (e) {
    toast("Não deu para aplicar: " + e.message, "err");
  }
  busy = false;
  renderBar();
};

$("discard").onclick = () => {
  stopRecording();
  draft = copy(server.applied);
  macroId = draft.macros[0]?.id ?? null;
  renderAll();
};

function edited() {
  renderBar();
  scene?.redraw();
}

function renderAll() {
  if (!draft) return;
  document.body.dataset.section = section;
  renderNav();
  renderCallouts();
  renderPanel();
  renderDevice();
  renderBar();
  scene?.redraw();
}

// ------------------------------------------------------------------ call-outs

const LEFT = [0, 3, 4], RIGHT = [1, 2, 5];

function actionName(button) {
  if (button.action === "key") return comboName(button.mods, button.key);
  if (button.action === "macro") return "Macro: " + (draft.macros.find(m => m.id === button.macro)?.name ?? "?");
  return ACTION_NAMES[button.action] ?? button.action;
}

function renderCallouts() {
  const show = section === "buttons" && scene;
  $("callouts").innerHTML = show ? BUTTONS.map((name, i) =>
    `<button class="callout ${selected === i ? "on" : ""}" data-i="${i}"><small>${name}</small><b>${esc(actionName(draft.buttons[i]))}</b></button>`).join("") : "";
  $("wires").innerHTML = show ? BUTTONS.map((_, i) => `<g data-i="${i}"><path/><circle r="3.500"/></g>`).join("") : "";
  $("dragHint").hidden = !scene;
}

function layoutCallouts(project) {
  const labels = $("callouts").children;
  if (!labels.length) return;
  const width = $("stage").clientWidth, height = $("stage").clientHeight;
  for (const [side, order] of [[0, LEFT], [1, RIGHT]]) {
    order.forEach((i, row) => {
      const label = labels[i];
      const x = side ? width - label.offsetWidth - 2 : 2;
      const y = height * [0.2, 0.46, 0.74][row];
      label.style.left = x + "px";
      label.style.top = y + "px";
      const a = project(i);
      const edge = side ? x : x + label.offsetWidth;
      const elbow = edge + (side ? -18 : 18);
      const group = $("wires").children[i];
      group.firstChild.setAttribute("d", `M${edge} ${y}H${elbow}L${a.x} ${a.y}`);
      group.lastChild.setAttribute("cx", a.x);
      group.lastChild.setAttribute("cy", a.y);
      group.setAttribute("class", `${selected === i ? "on" : ""} ${a.hidden ? "behind" : ""}`);
    });
  }
}

$("callouts").onclick = e => {
  const label = e.target.closest(".callout");
  if (label) pick(+label.dataset.i);
};
$("callouts").onmouseover = e => {
  const label = e.target.closest(".callout");
  scene?.hover(label ? +label.dataset.i : null);
};
$("callouts").onmouseout = () => scene?.hover(null);

function pick(i) {
  if (section !== "buttons") {
    section = "buttons";
    stopRecording();
  }
  selected = i;
  const action = draft.buttons[i].action;
  category = action === "key" ? "Tecla" : action === "macro" ? "Macro"
    : Object.keys(CATEGORIES).find(c => CATEGORIES[c].includes(action)) ?? "Mouse";
  scene?.select(i);
  scene?.turnOver(BUTTON_VIEW[i] === "under");
  scene?.setView(BUTTON_VIEW[i]);
  renderAll();
}

// ------------------------------------------------------------------ panel

function renderPanel() {
  const panel = $("panel");
  const scroll = panel.dataset.key === section + selected ? panel.scrollTop : 0;
  panel.dataset.key = section + selected;
  panel.replaceChildren();
  ({ buttons: buttonsPanel, dpi: dpiPanel, perf: perfPanel, power: powerPanel, macros: macrosPanel, settings: settingsPanel })[section](panel);
  panel.querySelectorAll("input[type=range]").forEach(fillRange);
  panel.scrollTop = scroll;
}

function setButton(value) {
  draft.buttons[selected] = value;
  renderCallouts();
  renderPanel();
  edited();
}

function buttonsPanel(panel) {
  if (selected === null) {
    panel.append(html(`<h1>Botões</h1><p class="sub">Clique num botão do mouse, ou na lista, para trocar o que ele faz.</p>
      <h3>Como está</h3><div class="card buttonlist">${BUTTONS.map((n, i) =>
        `<button data-i="${i}"><span>${n}</span><span>${esc(actionName(draft.buttons[i]))}</span></button>`).join("")}</div>`));
    panel.querySelector(".buttonlist").onclick = e => {
      const b = e.target.closest("button");
      if (b) pick(+b.dataset.i);
    };
    return;
  }
  const current = draft.buttons[selected];
  const tabs = ["Mouse", "DPI", "Tecla", "Atalhos", "Mídia", "Sistema", "Macro"];
  panel.append(html(`<button class="back">‹ Todos os botões</button>
    <h1>${BUTTONS[selected]}</h1>
    <p class="sub">${selected === 5 ? "Fica embaixo do mouse. " : ""}Hoje: ${esc(actionName(current))}</p>
    <div class="tabs">${tabs.map(t => `<button data-tab="${t}" class="${t === category ? "on" : ""}">${t}</button>`).join("")}</div>
    <div id="choices"></div>`));
  panel.querySelector(".back").onclick = () => go("buttons");
  panel.querySelector(".tabs").onclick = e => {
    if (!e.target.dataset.tab) return;
    category = e.target.dataset.tab;
    renderPanel();
  };
  const box = panel.querySelector("#choices");
  if (category === "Tecla") return keyChooser(box, current);
  if (category === "Macro") return macroChooser(box, current);
  box.append(html(`<div class="chips">${CATEGORIES[category].map(a =>
    `<button data-action="${a}" class="${current.action === a ? "on" : ""}">${ACTION_NAMES[a]}</button>`).join("")}</div>`));
  box.onclick = e => {
    if (e.target.dataset.action) setButton({ action: e.target.dataset.action });
  };
}

function keyChooser(box, current) {
  const mods = current.action === "key" ? current.mods : 0;
  const key = current.action === "key" ? current.key : 0;
  box.append(html(`<div class="capture" tabindex="0"><b>${current.action === "key" ? esc(comboName(mods, key)) : "Clique aqui"}</b>
      <span class="sub">e aperte a tecla ou combinação</span></div>
    <h3>Ou monte na mão</h3>
    <div class="mods">${["Ctrl", "Shift", "Alt", "Win"].map((n, i) =>
      `<button data-bit="${1 << i}" class="${mods & (1 << i) ? "on" : ""}">${n}</button>`).join("")}</div>
    <select style="width:100%"><option value="0">Escolha uma tecla…</option>${KEYS.filter(k => k[1] < 0xE0).map(([, usage, name]) =>
      `<option value="${usage}" ${usage === key ? "selected" : ""}>${name}</option>`).join("")}</select>`));
  const set = (m, k) => (m || k ? setButton({ action: "key", mods: m, key: k }) : null);
  const capture = box.querySelector(".capture");
  capture.onkeydown = e => {
    e.preventDefault();
    const found = KEYS.find(k => k[0] === e.code);
    if (!found || found[1] >= 0xE0) return; // wait for the non-modifier key
    set((e.ctrlKey ? 1 : 0) | (e.shiftKey ? 2 : 0) | (e.altKey ? 4 : 0) | (e.metaKey ? 8 : 0), found[1]);
  };
  box.querySelector(".mods").onclick = e => {
    if (e.target.dataset.bit) set(mods ^ +e.target.dataset.bit, key);
  };
  box.querySelector("select").onchange = e => set(mods, +e.target.value);
}

function macroChooser(box, current) {
  box.append(html(`${draft.macros.length ? `<div class="chips">${draft.macros.map(m =>
      `<button data-macro="${m.id}" class="${current.macro === m.id && current.action === "macro" ? "on" : ""}">${esc(m.name)}</button>`).join("")}</div>`
    : '<p class="sub">Você ainda não criou nenhuma macro.</p>'}
    <button class="primary" id="newMacro" style="margin-top:12px">Criar nova macro</button>`));
  box.onclick = e => {
    if (e.target.dataset.macro) setButton({ action: "macro", macro: e.target.dataset.macro });
    if (e.target.id === "newMacro") {
      const index = selected;
      const macro = addMacro();
      draft.buttons[index] = { action: "macro", macro: macro.id };
      go("macros");
      edited();
    }
  };
}

// ---------- DPI

const toSlider = dpi => (dpi <= 10000 ? dpi / 50 : dpi / 100 + 100);
const fromSlider = s => snapDpi(s <= 200 ? s * 50 : (s - 100) * 100);
function snapDpi(dpi) {
  dpi = Math.max(50, Math.min(25000, Math.round(dpi)));
  const step = dpi <= 10000 ? 50 : 100;
  let value = Math.floor((dpi + step / 2) / step) * step;
  if (value > 20000 && value <= 24000 && value % 200) value += 100;
  return value;
}

function dpiPanel(panel) {
  const { stages, active } = draft.dpi;
  panel.append(html(`<h1>DPI</h1><p class="sub">Sensibilidade do sensor. O botão DPI alterna entre os níveis ligados; o marcado em azul é o atual.</p>
    <div class="bignum"><b id="big">${stages[active].dpi}</b><span>DPI</span></div>
    ${stages.map((s, i) => `<div class="stage ${i === active ? "on" : ""} ${s.on ? "" : "off"}" data-i="${i}">
      <div class="head">
        <input type="color" value="${s.color}" title="Cor do nível">
        <span>Nível ${i + 1}</span>
        <input type="number" min="50" max="25000" step="50" value="${s.dpi}">
        <input type="checkbox" class="switch" ${s.on ? "checked" : ""} ${i === active ? "disabled" : ""} title="Ligar nível">
      </div>
      ${i === active ? `<div class="slide"><input type="range" min="1" max="350" value="${toSlider(s.dpi)}"></div>` : ""}
    </div>`).join("")}`));
  panel.querySelectorAll(".stage").forEach(row => {
    const i = +row.dataset.i;
    const stage = stages[i];
    const number = row.querySelector("input[type=number]");
    row.onclick = e => {
      if (e.target.closest("input") || i === draft.dpi.active) return;
      draft.dpi.active = i;
      stage.on = true;
      renderPanel();
      edited();
    };
    row.querySelector("input[type=color]").oninput = e => { stage.color = e.target.value; edited(); };
    number.onchange = () => {
      stage.dpi = snapDpi(+number.value || stage.dpi);
      renderPanel();
      edited();
    };
    row.querySelector(".switch").onchange = e => { stage.on = e.target.checked; renderPanel(); edited(); };
    const range = row.querySelector("input[type=range]");
    if (range) range.oninput = () => {
      stage.dpi = fromSlider(+range.value);
      number.value = stage.dpi;
      $("big").textContent = stage.dpi;
      fillRange(range);
      edited();
    };
  });
}

// ---------- performance and power

function slider(key, label, min, max, step, format, note = "") {
  return `<div class="stack"><div class="top"><label>${label}</label><output data-out="${key}">${format(draft[key])}</output></div>
    <input type="range" data-key="${key}" min="${min}" max="${max}" step="${step}" value="${draft[key]}">
    ${note ? `<small>${note}</small>` : ""}</div>`;
}

function bindSliders(panel, formats) {
  panel.querySelectorAll("input[data-key]").forEach(input => {
    input.oninput = () => {
      draft[input.dataset.key] = +input.value;
      panel.querySelector(`[data-out="${input.dataset.key}"]`).textContent = formats[input.dataset.key](+input.value);
      fillRange(input);
      edited();
    };
  });
}

const ms = v => `${v} ms`;
const minutes = v => `${String(v).replace(".", ",")} min`;

let gaps = [], lastStamp = 0;

function perfPanel(panel) {
  const same = p => Object.entries(p).every(([k, v]) => Number(draft[k]) === v);
  panel.append(html(`<h1>Desempenho</h1><p class="sub">Velocidade de resposta e correções do sensor.</p>
    <h3>Modos prontos</h3>
    <div class="seg" id="presets">${Object.keys(PRESETS).map(n => `<button data-preset="${n}" class="${same(PRESETS[n]) ? "on" : ""}">${n}</button>`).join("")}</div>
    <h3>Taxa de resposta</h3>
    <div class="seg" id="polling">${[125, 250, 500, 1000].map(hz => `<button data-hz="${hz}" class="${draft.polling === hz ? "on" : ""}">${hz} Hz</button>`).join("")}</div>
    <h3>Clique</h3>
    <div class="card">${slider("debounce", "Tempo de resposta (debounce)", 4, 50, 2, ms, "Menor é mais rápido. Se der clique duplo sozinho, aumente.")}</div>
    <h3>Sensor</h3>
    <div class="card">
      <label class="line"><span>Controle de ripple<small>Suaviza tremidas em DPI alto</small></span><input type="checkbox" class="switch" data-flag="ripple" ${draft.ripple ? "checked" : ""}></label>
      <label class="line"><span>Angle snapping<small>Ajuda a traçar linhas retas</small></span><input type="checkbox" class="switch" data-flag="angle_snap" ${draft.angle_snap ? "checked" : ""}></label>
    </div>
    <h3>Teste real</h3>
    <div id="hzpad"><b id="hz">0 Hz</b><span>faça círculos rápidos aqui dentro</span></div>`));
  panel.querySelector("#presets").onclick = e => {
    if (!e.target.dataset.preset) return;
    Object.assign(draft, PRESETS[e.target.dataset.preset]);
    renderPanel();
    edited();
  };
  panel.querySelector("#polling").onclick = e => {
    if (!e.target.dataset.hz) return;
    draft.polling = +e.target.dataset.hz;
    renderPanel();
    edited();
  };
  panel.querySelectorAll("[data-flag]").forEach(box => {
    box.onchange = () => { draft[box.dataset.flag] = box.checked; edited(); };
  });
  bindSliders(panel, { debounce: ms });
  gaps = [];
  const pad = panel.querySelector("#hzpad");
  pad.addEventListener("onpointerrawupdate" in window ? "pointerrawupdate" : "pointermove", e => {
    const list = e.getCoalescedEvents?.() ?? [];
    for (const s of list.length ? list : [e]) {
      const gap = s.timeStamp - lastStamp;
      lastStamp = s.timeStamp;
      if (gap > 0 && gap < 40) gaps.push(gap);
    }
    if (gaps.length > 200) gaps = gaps.slice(-200);
  });
}

setInterval(() => {
  if (gaps.length < 20 || !$("hz")) return;
  const sorted = [...gaps].sort((a, b) => a - b);
  $("hz").textContent = Math.round(1000 / sorted[sorted.length >> 1]) + " Hz";
}, 300);

function powerPanel(panel) {
  const b = server.battery;
  panel.append(html(`<h1>Energia</h1><p class="sub">Quando o mouse deve descansar para poupar bateria.</p>
    <div class="bignum"><b>${b ?? "–"}</b><span>% de bateria</span></div>
    <h3>Descanso</h3>
    <div class="card">
      ${slider("sleep", "Dormir depois de parado", 0.5, 30, 0.5, minutes)}
      ${slider("deep_sleep", "Sono profundo", 1, 60, 1, minutes, "No sono profundo o mouse só volta com um clique.")}
    </div>
    <h3>Dock</h3>
    <p class="sub">O LED da dock não passa pelo computador: toque no sensor dela para trocar a cor, ou segure o dedo para apagar.</p>`));
  bindSliders(panel, { sleep: minutes, deep_sleep: minutes });
}

// ---------- macros

const macroBytes = m => m.events.reduce((n, e) => n + (e.delay > 127 ? 4 : 2), 0);

function addMacro() {
  const macro = { id: "m" + Date.now().toString(36), name: `Macro ${draft.macros.length + 1}`, mode: "times", repeat: 1, events: [] };
  draft.macros.push(macro);
  macroId = macro.id;
  return macro;
}

function stopRecording() {
  if (!recording) return;
  removeEventListener("keydown", recording.key, true);
  removeEventListener("keyup", recording.key, true);
  removeEventListener("mousedown", recording.mouse, true);
  removeEventListener("mouseup", recording.mouse, true);
  recording = null;
}

function startRecording(macro, realDelays) {
  let last = null;
  const push = (key, down) => {
    const now = performance.now();
    const previous = macro.events.at(-1);
    if (last !== null && previous && realDelays) previous.delay = Math.max(1, Math.min(25000, Math.round(now - last)));
    last = now;
    macro.events.push({ key, down, delay: 10 });
    if (macroBytes(macro) >= MACRO_BYTES - 3) {
      stopRecording();
      toast("A memória dessa macro encheu.", "err");
    }
    renderPanel();
    edited();
  };
  recording = {
    key(e) {
      e.preventDefault();
      e.stopPropagation();
      const found = KEYS.find(k => k[0] === e.code);
      if (found && !e.repeat) push(found[1], e.type === "keydown");
    },
    mouse(e) {
      if (!e.target.closest?.("#recordArea")) return;
      e.preventDefault();
      const key = MOUSE_KEYS[e.button];
      if (key) push(key[0], e.type === "mousedown");
    },
  };
  addEventListener("keydown", recording.key, true);
  addEventListener("keyup", recording.key, true);
  addEventListener("mousedown", recording.mouse, true);
  addEventListener("mouseup", recording.mouse, true);
}

let realDelays = true;

function macrosPanel(panel) {
  const macro = draft.macros.find(m => m.id === macroId);
  panel.append(html(`<h1>Macros</h1><p class="sub">Uma sequência de teclas e cliques num botão só. Fica gravada no próprio mouse.</p>
    <div class="pills">${draft.macros.map(m => `<button data-id="${m.id}" class="${m.id === macroId ? "on" : ""}">${esc(m.name)}</button>`).join("")}<button id="add">＋ Nova</button></div>`));
  panel.querySelector(".pills").onclick = e => {
    if (e.target.id === "add") { stopRecording(); addMacro(); edited(); }
    else if (e.target.dataset.id) { stopRecording(); macroId = e.target.dataset.id; }
    else return;
    renderPanel();
  };
  if (!macro) return;
  const used = macroBytes(macro);
  const owners = draft.buttons.flatMap((b, i) => (b.action === "macro" && b.macro === macro.id ? [i] : []));
  panel.append(html(`<div class="row"><input type="text" id="name" maxlength="30" value="${esc(macro.name)}" style="flex:1"><button class="danger" id="remove">Excluir</button></div>
    <h3>Como repete</h3>
    <div class="seg" id="mode">${[["times", "Quantas vezes"], ["toggle", "Até apertar algo"], ["hold", "Enquanto segurar"]].map(([id, n]) =>
      `<button data-mode="${id}" class="${macro.mode === id ? "on" : ""}">${n}</button>`).join("")}</div>
    ${macro.mode === "times" ? `<div class="row" style="margin-top:8px"><span class="sub">Repetir</span><input type="number" id="repeat" min="1" max="255" value="${macro.repeat}"><span class="sub">vez(es)</span></div>` : ""}
    <h3>Gravação</h3>
    <div class="row">
      <button class="record ${recording ? "live" : "primary"}" id="record">${recording ? "■ Parar" : "● Gravar"}</button>
      <select id="delays"><option value="1" ${realDelays ? "selected" : ""}>com o meu ritmo</option><option value="0" ${realDelays ? "" : "selected"}>10 ms entre cada</option></select>
      <button class="ghost" id="clear" ${macro.events.length ? "" : "disabled"}>Limpar</button>
    </div>
    ${recording ? '<div class="capture" id="recordArea" style="margin-top:10px"><b>Gravando…</b><span class="sub">digite no teclado ou clique aqui dentro</span></div>' : ""}
    <h3>Passos (${macro.events.length})</h3>
    <div class="card events">${macro.events.length ? macro.events.map((ev, i) => `<div class="event" data-i="${i}">
        <i class="${ev.down ? "" : "up"}" title="${ev.down ? "aperta" : "solta"}">${ev.down ? "↓" : "↑"}</i><span>${esc(keyName(ev.key))}</span>
        <label class="sub"><input type="number" min="1" max="25000" value="${ev.delay}"> ms</label>
        <button data-op="up" title="Subir">▲</button><button data-op="down" title="Descer">▼</button><button data-op="del" title="Apagar">✕</button></div>`).join("")
      : '<p class="sub" style="padding:10px 0">Nada gravado ainda.</p>'}</div>
    <div class="meter ${used > MACRO_BYTES ? "full" : ""}"><i style="width:${Math.min(100, (used / MACRO_BYTES) * 100)}%"></i></div>
    <p class="sub" style="font-size:11.500px;margin-top:4px">Memória usada: ${used} de ${MACRO_BYTES}</p>
    <div class="row" style="margin-top:10px"><select id="tap" style="flex:1"><option value="">Adicionar toque…</option>${[...MOUSE_KEYS.filter(Boolean), ...KEYS.map(k => [k[1], k[2]])].map(([usage, n]) =>
      `<option value="${usage}">${n}</option>`).join("")}</select></div>
    <h3>Usar em qual botão</h3>
    <div class="chips" id="assign">${BUTTONS.map((n, i) => `<button data-i="${i}" class="${owners.includes(i) ? "on" : ""}">${n}</button>`).join("")}</div>`));

  const redraw = () => { renderPanel(); edited(); };
  const q = s => panel.querySelector(s);
  q("#name").onchange = e => { macro.name = e.target.value.trim() || macro.name; redraw(); };
  q("#remove").onclick = async () => {
    if (!(await ask(`Excluir a macro "${macro.name}"?`))) return;
    stopRecording();
    draft.macros = draft.macros.filter(m => m !== macro);
    owners.forEach(i => (draft.buttons[i] = { action: ["left", "right", "middle", "forward", "back", "dpi_cycle"][i] }));
    macroId = draft.macros[0]?.id ?? null;
    redraw();
  };
  q("#mode").onclick = e => { if (e.target.dataset.mode) { macro.mode = e.target.dataset.mode; redraw(); } };
  if (q("#repeat")) q("#repeat").onchange = e => { macro.repeat = Math.max(1, Math.min(255, +e.target.value || 1)); redraw(); };
  q("#delays").onchange = e => { realDelays = e.target.value === "1"; };
  q("#record").onclick = e => {
    e.currentTarget.blur();
    recording ? stopRecording() : startRecording(macro, realDelays);
    renderPanel();
  };
  q("#clear").onclick = () => { macro.events = []; redraw(); };
  q(".events").onclick = e => {
    const op = e.target.dataset.op;
    if (!op) return;
    const i = +e.target.closest(".event").dataset.i;
    const [item] = macro.events.splice(i, 1);
    if (op !== "del") macro.events.splice(Math.max(0, i + (op === "up" ? -1 : 1)), 0, item);
    redraw();
  };
  q(".events").onchange = e => {
    const i = +e.target.closest(".event").dataset.i;
    macro.events[i].delay = Math.max(1, Math.min(25000, Math.round(+e.target.value || 10)));
    redraw();
  };
  q("#tap").onchange = e => {
    const key = +e.target.value;
    if (!key) return;
    macro.events.push({ key, down: true, delay: 10 }, { key, down: false, delay: 10 });
    redraw();
  };
  q("#assign").onclick = e => {
    const button = e.target.closest("button");
    if (!button) return;
    const i = +button.dataset.i;
    draft.buttons[i] = owners.includes(i)
      ? { action: ["left", "right", "middle", "forward", "back", "dpi_cycle"][i] }
      : { action: "macro", macro: macro.id };
    redraw();
  };
}

// ---------- profiles and settings

async function profile(body) {
  try {
    const applied = server.applied;
    load(await api("/api/profile", body));
    server.applied = applied;
    renderAll();
  } catch (e) {
    toast("Não deu certo: " + e.message, "err");
  }
}

const unsaved = () => stable(draft) !== stable(server.settings);

function replaceDraft(settings, message) {
  draft = { ...copy(settings), macros: settings.macros ?? [] };
  macroId = draft.macros[0]?.id ?? null;
  renderAll();
  toast(message);
}

function settingsPanel(panel) {
  panel.append(html(`<h1>Perfis e ajustes</h1><p class="sub">Guarde um jeito de usar para cada jogo ou tarefa.</p>
    <h3>Perfis</h3>
    <div class="chips" id="profiles">${server.profiles.map((n, i) => `<button data-i="${i}" class="${i === server.active ? "on" : ""}">${esc(n)}</button>`).join("")}</div>
    <div class="row" style="margin-top:10px">
      <button id="new">Novo</button><button id="rename">Renomear</button>
      <button id="delete" class="danger" ${server.profiles.length > 1 ? "" : "disabled"}>Excluir</button>
      <button id="export">Exportar</button><button id="import">Importar</button>
      <input type="file" id="file" accept=".json" hidden>
    </div>
    <h3>Cor do mouse na tela</h3>
    <div class="seg" id="finish">${[["white", "Branco"], ["black", "Preto"]].map(([id, n]) => `<button data-color="${id}" class="${server.color === id ? "on" : ""}">${n}</button>`).join("")}</div>
    <h3>Restaurar</h3>
    <div class="card">
      <div class="line"><span>Padrão de fábrica<small>Botões, DPI e tudo mais</small></span><button id="defaults">Carregar</button></div>
      ${server.original ? `<div class="line"><span>Do programa original<small>O que está salvo no Attack Shark</small></span><button id="fromOriginal">Puxar</button></div>
      <div class="line"><span>Programa original<small>Se precisar dele para algo</small></span><button id="original">Abrir</button></div>` : ""}
    </div>`));
  const q = s => panel.querySelector(s);
  const keep = async () => !unsaved() || (await ask("Descartar as alterações que ainda não foram aplicadas?"));
  q("#profiles").onclick = async e => {
    const b = e.target.closest("button");
    if (b && +b.dataset.i !== server.active && (await keep())) profile({ op: "select", index: +b.dataset.i });
  };
  q("#new").onclick = async () => {
    const name = await ask("Nome do novo perfil", `Perfil ${server.profiles.length + 1}`);
    if (name) profile({ op: "create", name, settings: draft });
  };
  q("#rename").onclick = async () => {
    const name = await ask("Novo nome", server.profiles[server.active]);
    if (!name) return;
    const keepDraft = draft;
    await profile({ op: "rename", name });
    draft = keepDraft;
    renderAll();
  };
  q("#delete").onclick = async () => {
    if (await ask(`Excluir o perfil "${server.profiles[server.active]}"?`)) profile({ op: "delete" });
  };
  q("#export").onclick = () => {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([JSON.stringify({ name: server.profiles[server.active], settings: draft }, null, 1)], { type: "application/json" }));
    a.download = server.profiles[server.active].replace(/[^\p{L}\p{N} _-]/gu, "") + ".json";
    a.click();
    URL.revokeObjectURL(a.href);
  };
  q("#import").onclick = () => q("#file").click();
  q("#file").onchange = async e => {
    try {
      const data = JSON.parse(await e.target.files[0].text());
      await profile({ op: "create", name: data.name, settings: data.settings });
    } catch {
      toast("Esse arquivo não é um perfil do app.", "err");
    }
  };
  q("#finish").onclick = e => {
    if (!e.target.dataset.color) return;
    server.color = e.target.dataset.color;
    scene?.setFinish(server.color);
    api("/api/color", { color: server.color });
    renderPanel();
  };
  q("#defaults").onclick = async () => replaceDraft((await api("/api/defaults", {})).settings, "Padrão carregado. Aplique para enviar ao mouse.");
  if (server.original) {
    q("#fromOriginal").onclick = async () => {
      const { settings } = await api("/api/import", {});
      settings ? replaceDraft(settings, "Configurações do programa original carregadas.") : toast("Não consegui ler o arquivo do programa original.", "err");
    };
    q("#original").onclick = () => api("/api/original", {});
  }
}

// ------------------------------------------------------------------ start

addEventListener("pagehide", () => navigator.sendBeacon(`/api/bye?t=${TOKEN}`));
addEventListener("keydown", e => {
  if (e.key === "Escape" && !recording && selected !== null && !$("modal").open) go("buttons");
});

await refresh();
setInterval(refresh, 1500);

try {
  const { createScene } = await import("./scene.js");
  scene = await createScene($("view3d"), { onPick: pick, onFrame: layoutCallouts });
  scene.setFinish(server?.color);
  if (section !== "buttons") scene.setView(section);
  renderAll();
} catch (error) {
  console.error(error);
  $("view3d").innerHTML = '<p class="fallback">Não consegui desenhar o mouse em 3D neste navegador.<br>As configurações continuam funcionando pelo painel ao lado.</p>';
}
