"use strict";
const TOKEN = document.querySelector('meta[name="token"]').content;
const $ = (id) => document.getElementById(id);

/* ---------------------------------------------------------------- tiny DOM helper */
function h(tag, props, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") el.className = v;
    else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "style") el.style.cssText = v;
    else if (k in el && k !== "list") el[k] = v;
    else el.setAttribute(k, v);
  }
  el.append(...children.flat().filter((c) => c !== null && c !== undefined && c !== false));
  return el;
}
const button = (text, onclick, props) => h("button", { type: "button", onclick, ...props }, text);
const explain = (...content) => h("div", { class: "explain" }, ...content);
const segmented = (options, current, pick) =>
  h("div", { class: "seg" }, options.map(([value, text]) =>
    button(text, () => pick(value), { class: value === current ? "on" : "" })));

/* A button that asks "are you sure?" in place, without a browser dialog. */
function confirmButton(text, action, props) {
  let armed = false;
  const el = button(text, () => {
    if (!armed) {
      armed = true;
      el.textContent = "Clique de novo para confirmar";
      setTimeout(() => { armed = false; el.textContent = text; }, 4000);
    } else action();
  }, { class: "danger", ...props });
  return el;
}

function slider(label, help, value, min, max, step, format, onchange, disabled) {
  const out = h("output", {}, format(value));
  const input = h("input", {
    type: "range", min, max, step, value, disabled,
    "aria-label": label,
    oninput: (e) => { out.textContent = format(Number(e.target.value)); },
    onchange: (e) => onchange(Number(e.target.value)),
  });
  input.value = value;
  return h("div", { class: "slider" + (disabled ? " off" : "") },
    h("div", { class: "top" }, h("span", {}, label), out), input,
    help ? h("div", { class: "dim small" }, help) : null);
}

function toggle(title, help, checked, onchange) {
  return h("label", { class: "switch" },
    h("input", { type: "checkbox", checked, onchange: (e) => onchange(e.target.checked) }),
    h("div", {}, h("div", {}, title), help ? h("div", { class: "dim small" }, help) : null));
}

let toastTimer;
function toast(text, isError) {
  const t = $("toast");
  t.textContent = text;
  t.className = "show" + (isError ? " error" : "");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { t.className = ""; }, isError ? 6000 : 2000);
}

/* ---------------------------------------------------------------- server */
async function api(path, body) {
  const res = await fetch(path, {
    method: body ? "POST" : "GET",
    headers: { "X-Token": TOKEN, "Content-Type": "application/json" },
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await res.json();
  if (!res.ok) throw new Error(data.error || "erro " + res.status);
  return data;
}

let chain = Promise.resolve();
/* Changes go to the keyboard one at a time. Resolves to true when it was saved. */
function save(path, body, done = "Salvo no teclado ✓") {
  const job = chain.then(async () => {
    try {
      S = await api(path, body);
      toast(done);
      render();
      return true;
    } catch (error) {
      toast("Não deu: " + error.message, true);
      await refresh();
      return false;
    }
  });
  chain = job;
  return job;
}

async function refresh() {
  try {
    S = await api("/api/state");
  } catch (error) {
    S = { connected: false, error: error.message };
  }
  render();
}

/* ---------------------------------------------------------------- state */
let S = { connected: false };
const ui = {
  tab: "keys", layer: "base", sel: [], group: "Teclado",
  combo: { mods: [], id: "KeyC" },
  travel: null, live: null, liveMode: "off", lastKey: null,
  adv: null,
  macro: null, macroMode: "once", macroCount: 3,
  paint: "#ff0000",
};

/* x, y, width in key units; the number is the position in the keyboard's key matrix. */
const LAYOUT = [
  [[0], [1], [2], [3], [4], [5], [6], [7], [8], [9], [10], [11], [12], [13, 2], [14]],
  [[15, 1.5], [16], [17], [18], [19], [20], [21], [22], [23], [24], [25], [26], [27], [43, 1.5, 2], [29]],
  [[30, 1.75], [31], [32], [33], [34], [35], [36], [37], [38], [39], [40], [41], [42], [null, 1.25], [44]],
  [[45, 1.25], [46], [47], [48], [49], [50], [51], [52], [53], [54], [55], [56], [57, 1.75], [58], [59]],
  [[60, 1.25], [61, 1.25], [62, 1.25], [66, 6.25], [69], [70], [71], [72], [73], [74]],
];
const ALL_KEYS = LAYOUT.flat().map((k) => k[0]).filter((i) => i !== null);

const SHORT = {
  Escape: "Esc", Backspace: "⌫", CapsLock: "Caps", ShiftLeft: "Shift", ShiftRight: "Shift",
  ControlLeft: "Ctrl", ControlRight: "Ctrl", MetaLeft: "Win", MetaRight: "Win", AltLeft: "Alt", AltRight: "AltGr",
  Space: "Espaço", PageUp: "PgUp", PageDown: "PgDn", PrintScreen: "PrtSc", ScrollLock: "ScrLk", Delete: "Del",
  Insert: "Ins", Disabled: "—", PLAY: "⏯", STOP: "⏹", PREV: "⏮", NEXT: "⏭", VOL_DEC: "Vol−", VOL_ADD: "Vol+", Mute: "Mudo",
  MS_LEFT: "Clique E", MS_RIGHT: "Clique D", MS_MIDDLE: "Meio", MS_BACK_KEY: "Voltar", MS_FORWORD_KEY: "Avançar",
};
const ADV_NAMES = { socd: "SOCD", rs: "RS", mt: "MT", tgl: "TGL", dks: "DKS" };

const entry = (id) => S.catalog.find((k) => k.id === id);
const label = (id) => (id && entry(id) ? entry(id).label : "?");
const short = (id) => SHORT[id] || label(id);

function actionText(a, full) {
  if (a.kind === "key") return full ? label(a.id) : short(a.id);
  if (a.kind === "combo") return a.mods.map(short).concat(short(a.id)).join("+");
  if (a.kind === "macro") return (full ? "Macro " : "M") + (a.index + 1);
  if (a.kind === "advanced") return full ? "Tecla avançada " + ADV_NAMES[a.type] : ADV_NAMES[a.type];
  if (a.kind === "empty") return full ? "nada" : "";
  return "?";
}
/* The name printed on the physical key. */
const printed = (i) => (i === null ? "" : actionText(S.defaultKeys[i], false));
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/* ---------------------------------------------------------------- keyboard drawing */
function keyColor(i) {
  const s = S.settings;
  if (s.mode === 18 || !s.brightness) return null;
  if (s.mode === 17) return S.colors[i];
  if (s.mode === 16) return ["#ff4d6d", "#9be030", "#22c3ee", "#f6a04d"][s.gradient] || "#ffffff";
  const controls = S.lightModes[s.mode].controls;
  if (controls.includes("color") && !s.multicolor) return s.color;
  return "hsl(" + ((i * 23) % 360) + " 90% 62%)";
}

function drawBoard() {
  const board = $("board");
  const keys = [];
  LAYOUT.forEach((row, y) => {
    let x = 0;
    for (const [i, w = 1, height = 1] of row) {
      if (i !== null) keys.push(keyCap(i, x, y, w, height));
      x += w;
    }
  });
  board.replaceChildren(...keys);
}

function keyCap(i, x, y, w, height) {
  const cap = h("div", { class: "cap" });
  const classes = ["key"];
  if (height > 1) classes.push("enter");
  const picked = ui.tab === "advanced" ? (ui.adv ? ui.adv.keys : []) : ui.sel;
  if (picked.includes(i)) classes.push("sel");
  let glow = null;

  if (ui.tab === "travel") {
    const t = S.travel[i];
    cap.append(h("div", { class: "fill" }), h("span", {}, printed(i)),
      h("span", { class: "sub" }, t.press.toFixed(1) + (t.rapid ? " ⚡" : "")));
    if (ui.liveMode === "calibration" && ui.live && ui.live.calibrated.includes(i)) classes.push("done");
  } else if (ui.tab === "lights") {
    cap.append(h("span", {}, printed(i)));
    glow = keyColor(i);
  } else {
    const fn = ui.tab === "keys" && ui.layer === "fn";
    const action = fn ? S.fnKeys[i] : S.keys[i];
    const unset = fn && action.kind === "empty";
    if (action.kind === "advanced") {
      cap.append(h("span", {}, printed(i)), h("span", { class: "badge" }, ADV_NAMES[action.type]));
    } else if (unset) {
      cap.append(h("span", { class: "sub" }, printed(i)));
    } else {
      const changed = fn || !same(action, S.defaultKeys[i]);
      cap.append(h("span", {}, actionText(action, false)));
      if (changed) cap.append(h("span", { class: "sub" }, printed(i)), h("i", { class: "mark" }));
    }
  }
  if (glow) classes.push("glow");
  const el = button(cap, () => clickKey(i), {
    class: classes.join(" "),
    "aria-label": "Tecla " + printed(i),
    style: `left:${(x / 16) * 100}%;top:${(y / 5) * 100}%;width:${(w / 16) * 100}%;height:${(height / 5) * 100}%` +
      (glow ? `;--glow:${glow}` : ""),
  });
  el.dataset.key = i;
  return el;
}

function clickKey(i) {
  if (ui.tab === "travel") {
    ui.sel = ui.sel.includes(i) ? ui.sel.filter((k) => k !== i) : ui.sel.concat(i);
    if (ui.sel.length === 1) ui.travel = { ...S.travel[ui.sel[0]] };
  } else if (ui.tab === "lights") {
    if (S.settings.mode !== 17) return toast("Para pintar tecla por tecla, escolha o modo “Por tecla”.");
    return save("/api/colors", { keys: [i], color: ui.paint });
  } else if (ui.tab === "advanced") {
    if (!ui.adv) return toast("Primeiro escolha uma das funções abaixo.");
    pickAdvancedKey(i);
  } else if (ui.tab !== "settings") {
    ui.sel = [i];
  }
  render();
}

/* ---------------------------------------------------------------- tab: key assignment */
const GROUPS = {
  "Teclado": ["Letras", "Números", "Símbolos", "Edição", "Navegação", "Modificadores", "Funções F", "Teclado numérico"],
  "Mídia e PC": ["Multimídia", "Atalhos do Windows", "Energia"],
  "Mouse": ["Mouse"],
  "Atalho": [],
  "Macro": [],
  "Especial": ["Especial"],
};

function assign(action) {
  if (!ui.sel.length) return toast("Clique primeiro numa tecla do desenho.", true);
  return save("/api/key", { layer: ui.layer, index: ui.sel[0], action });
}

function keysPanel() {
  const i = ui.sel.length ? ui.sel[0] : null;
  const current = i === null ? null : (ui.layer === "fn" ? S.fnKeys[i] : S.keys[i]);
  const parts = [
    h("div", { class: "head" },
      h("div", {},
        h("h2", {}, i === null ? "Trocar o que uma tecla faz" : "Tecla " + printed(i)),
        h("div", { class: "dim" }, i === null ? "Clique numa tecla no desenho e depois escolha a nova função."
          : "Hoje ela faz: " + (current.kind === "empty" ? "nada extra" : actionText(current, true)))),
      S.fnSupported ? segmented([["base", "Normal"], ["fn", "Segurando Fn"]], ui.layer, (v) => { ui.layer = v; render(); }) : null),
  ];
  if (ui.layer === "fn") {
    parts.push(explain("Segunda camada: o que você colocar aqui só acontece enquanto segura Fn. Ex.: Fn + I = Print Screen."));
  }
  parts.push(segmented(Object.keys(GROUPS).map((g) => [g, g]), ui.group, (g) => { ui.group = g; render(); }));

  if (ui.group === "Atalho") parts.push(comboEditor());
  else if (ui.group === "Macro") parts.push(macroAssign());
  else {
    for (const group of GROUPS[ui.group]) {
      parts.push(h("div", {}, h("h3", {}, group),
        h("div", { class: "choices" }, S.catalog.filter((k) => k.group === group).map((k) =>
          button(k.label, () => assign({ kind: "key", id: k.id }), {
            disabled: i === null,
            class: current && current.kind === "key" && current.id === k.id ? "on" : "",
          })))));
    }
  }
  parts.push(h("div", { class: "row" },
    button("Voltar esta tecla ao original", () => assign(null), { disabled: i === null }),
    confirmButton(ui.layer === "fn" ? "Limpar toda a camada Fn" : "Restaurar todas as teclas",
      () => save("/api/reset", { section: ui.layer === "fn" ? "fn_keys" : "keys" }))));
  return parts;
}

function keySelect(value, onchange, groups, placeholder) {
  const select = h("select", { onchange: (e) => onchange(e.target.value) },
    h("option", { value: "" }, placeholder || "escolha…"),
    groups.map((g) => h("optgroup", { label: g },
      S.catalog.filter((k) => k.group === g && k.id !== "Disabled").map((k) => h("option", { value: k.id }, k.label)))));
  select.value = value || "";
  return select;
}
const TYPING_GROUPS = ["Letras", "Números", "Símbolos", "Edição", "Navegação", "Funções F", "Modificadores", "Teclado numérico"];

function comboEditor() {
  const c = ui.combo;
  const mods = [["ControlLeft", "Ctrl"], ["ShiftLeft", "Shift"], ["AltLeft", "Alt"], ["MetaLeft", "Windows"]];
  return h("div", { class: "box" },
    explain("Um toque manda um atalho inteiro. Ex.: uma tecla só para Ctrl + C (copiar)."),
    h("div", { class: "row" },
      mods.map(([id, text]) => button(text, () => {
        c.mods = c.mods.includes(id) ? c.mods.filter((m) => m !== id) : c.mods.concat(id);
        render();
      }, { class: c.mods.includes(id) ? "on" : "" })),
      h("span", {}, "+"),
      keySelect(c.id, (v) => { c.id = v; }, TYPING_GROUPS.filter((g) => g !== "Modificadores"))),
    h("div", {}, button("Colocar atalho na tecla", () => assign({ kind: "combo", mods: c.mods, id: c.id }),
      { class: "primary", disabled: !ui.sel.length || !c.mods.length })));
}

const MACRO_MODES = [["once", "Tocar uma vez"], ["hold", "Repetir enquanto segurar"],
  ["toggle", "Repetir até apertar de novo"], ["count", "Tocar N vezes"]];

function macroAssign() {
  const list = S.macros.map((m, n) => [n, m]).filter(([, m]) => m.events.length);
  if (!list.length) {
    return h("div", { class: "box" }, explain("Você ainda não gravou nenhuma macro."),
      h("div", {}, button("Gravar uma macro", () => setTab("macros"), { class: "primary" })));
  }
  const mode = h("select", { onchange: (e) => { ui.macroMode = e.target.value; render(); } },
    MACRO_MODES.map(([v, t]) => h("option", { value: v }, t)));
  mode.value = ui.macroMode;
  return h("div", { class: "box" },
    h("div", { class: "row" }, "Quando apertar:", mode,
      ui.macroMode === "count" ? h("input", { type: "number", min: 1, max: 255, value: ui.macroCount,
        onchange: (e) => { ui.macroCount = Number(e.target.value); } }) : null),
    h("div", { class: "choices" }, list.map(([n]) => button("Macro " + (n + 1),
      () => assign({ kind: "macro", index: n, mode: ui.macroMode, count: ui.macroCount }), { disabled: !ui.sel.length }))));
}

/* ---------------------------------------------------------------- tab: actuation */
const PRESETS = [
  ["Digitação", "Aperta mais fundo, menos toque sem querer", { press: 1.8, release: 1.6, rapid: false }],
  ["Equilibrado", "Bom para o dia a dia", { press: 1.2, release: 1.0, rapid: true, rapid_press: 0.3, rapid_release: 0.3 }],
  ["Jogo", "Dispara quase no toque", { press: 0.5, release: 0.5, rapid: true, rapid_press: 0.1, rapid_release: 0.1 }],
];
const mm = (v) => v.toFixed(1) + " mm";

function travelPanel() {
  const info = S.info, step = info.step_mm;
  if (!ui.travel) ui.travel = { ...S.travel[ALL_KEYS[16]] };
  const t = ui.travel;
  const set = (key) => (value) => { t[key] = value; render(); };
  const select = (keys) => () => {
    ui.sel = keys;
    if (keys.length) ui.travel = { ...S.travel[keys[0]] };
    render();
  };
  const parts = [
    h("div", { class: "head" },
      h("div", {}, h("h2", {}, "Sensibilidade das teclas"),
        h("div", { class: "dim" }, "Teu teclado é magnético: ele mede quanto cada tecla afundou (até " + mm(info.travel_max * step) + ").")),
      h("div", { class: "row" },
        button("Todas", select(ALL_KEYS.slice())),
        button("WASD", select([17, 31, 32, 33])),
        button("Inverter", select(ALL_KEYS.filter((k) => !ui.sel.includes(k)))),
        button("Nenhuma", select([])))),
  ];
  if (ui.liveMode !== "off") return parts.concat(livePanel());
  parts.push(explain("1) Clique nas teclas no desenho (o número em cada uma é a profundidade atual; ⚡ = disparo rápido ligado).  2) Ajuste abaixo.  3) Clique em Aplicar."));
  parts.push(h("div", { class: "cards" }, PRESETS.map(([name, about, values]) =>
    button([h("b", {}, name), h("small", {}, about)], () => { Object.assign(t, values); render(); }))));
  parts.push(h("div", { class: "cols" },
    h("div", { class: "box" },
      slider("Ponto de acionamento", "Quanto precisa afundar para a letra sair. Menor = mais rápido e mais sensível.",
        t.press, info.press_min * step, info.press_max * step, step, mm, set("press")),
      slider("Ponto de soltura", t.rapid ? "Não é usado com o disparo rápido ligado." : "Até onde a tecla precisa voltar para soltar.",
        t.release, info.press_min * step, info.press_max * step, step, mm, set("release"), t.rapid)),
    h("div", { class: "box" },
      toggle("Disparo rápido (Rapid Trigger)", "A tecla solta assim que começa a subir e dispara de novo assim que desce, sem precisar voltar até o ponto fixo. Ótimo em jogo.", t.rapid, set("rapid")),
      slider("Descer para disparar", "Quanto precisa descer para apertar de novo.",
        t.rapid_press, info.rapid_min * step, info.rapid_max * step, step, mm, set("rapid_press"), !t.rapid),
      slider("Subir para soltar", "Quanto precisa subir para soltar.",
        t.rapid_release, info.rapid_min * step, info.rapid_max * step, step, mm, set("rapid_release"), !t.rapid)),
    h("div", { class: "box" },
      slider("Zona morta no fundo", "Ignora o finalzinho do curso. Aumente se uma tecla ficar falhando quando está toda apertada.",
        t.deadzone, 0, info.deadzone_max * step, step, mm, set("deadzone")))));
  parts.push(h("div", { class: "row" },
    button(ui.sel.length ? `Aplicar em ${ui.sel.length} tecla${ui.sel.length > 1 ? "s" : ""}` : "Selecione teclas para aplicar",
      () => save("/api/travel", { keys: ui.sel, changes: t }), { class: "primary", disabled: !ui.sel.length }),
    button("Testar o curso ao vivo", () => setLive("test")),
    button("Calibrar teclas", () => setLive("calibration")),
    confirmButton("Voltar todas ao padrão de fábrica", () => save("/api/reset", { section: "travel" }))));
  return parts;
}

function livePanel() {
  if (ui.liveMode === "calibration") {
    return [explain("Calibração: aperte CADA tecla até o fundo, devagar. A tecla fica verde quando o teclado registrou. Quando terminar, clique em Concluir."),
      h("div", { class: "big", id: "liveCount" }, "0 teclas calibradas"),
      h("div", {}, button("Concluir calibração", () => setLive("off"), { class: "primary" }))];
  }
  return [explain("Aperte qualquer tecla devagar e veja quanto ela afunda. A linha branca marca onde ela dispara."),
    h("div", { class: "box" },
      h("div", { class: "big", id: "liveText" }, "aperte uma tecla"),
      h("div", { class: "gauge" }, h("i", { id: "liveBar" }), h("b", { id: "liveMark", style: "left:-5px" }))),
    h("div", {}, button("Parar teste", () => setLive("off"), { class: "primary" }))];
}

let liveTimer = null;
async function setLive(mode) {
  clearTimeout(liveTimer);
  try {
    await api("/api/live", { mode });
  } catch (error) {
    return toast("Não deu: " + error.message, true);
  }
  ui.liveMode = mode;
  ui.live = { values: {}, calibrated: [] };
  ui.lastKey = null;
  render();
  if (mode !== "off") pollLive();
}

async function pollLive() {
  if (ui.liveMode === "off") return;
  try {
    const live = await api("/api/live");
    const before = ui.live.values;
    ui.live = live;
    const max = S.info.travel_max * S.info.step_mm;
    for (const [key, value] of Object.entries(live.values)) {
      if (value !== before[key]) ui.lastKey = Number(key);
      const el = document.querySelector(`[data-key="${key}"] .fill`);
      if (el) el.style.height = Math.min(100, (value / max) * 100) + "%";
    }
    for (const key of live.calibrated) {
      const el = document.querySelector(`[data-key="${key}"]`);
      if (el) el.classList.add("done");
    }
    if ($("liveCount")) $("liveCount").textContent = live.calibrated.length + " teclas calibradas";
    if ($("liveText") && ui.lastKey !== null && S.travel[ui.lastKey]) {
      const depth = live.values[ui.lastKey] || 0, point = S.travel[ui.lastKey].press;
      $("liveText").textContent = printed(ui.lastKey) + ": " + depth.toFixed(1) + " mm";
      $("liveBar").style.width = Math.min(100, (depth / max) * 100) + "%";
      $("liveBar").className = depth >= point ? "hit" : "";
      $("liveMark").style.left = (point / max) * 100 + "%";
    }
  } catch (error) {
    toast(error.message, true);
  }
  liveTimer = setTimeout(pollLive, 60);
}

/* ---------------------------------------------------------------- tab: advanced keys */
const ADVANCED = {
  socd: { name: "SOCD (Snap Tap)", keys: 2, short: "A e D juntas: quem vale?",
    about: "Escolha 2 teclas (ex.: A e D). Se as duas estiverem apertadas ao mesmo tempo, o teclado decide qual vale. Em jogo, troca de lado na hora sem precisar soltar a outra." },
  rs: { name: "RS (Rappy Snappy)", keys: 2, short: "Vence a que estiver mais funda",
    about: "Escolha 2 teclas. Vale a que estiver mais afundada. Se as duas forem até o fundo, as duas valem." },
  mt: { name: "Mod-Tap", keys: 1, short: "Toque faz uma coisa, segurar faz outra",
    about: "Uma tecla, duas funções. Ex.: Caps Lock com toque rápido = Esc, segurando = Ctrl." },
  tgl: { name: "Toggle", keys: 1, short: "Um toque liga, outro desliga",
    about: "Um toque rápido deixa a tecla apertada sozinha; outro toque solta. Segurando, ela funciona normal. Ex.: andar no jogo sem ficar segurando W." },
  dks: { name: "DKS (4 ações)", keys: 1, short: "Ações diferentes conforme a profundidade",
    about: "Até 4 teclas numa só, cada uma em um momento do aperto. Ex.: apertar um pouco = W; ir até o fundo = Shift (correr)." },
};
const MOMENTS = ["ao descer", "no fundo", "saindo do fundo", "ao soltar"];
const PRIORITIES = [["last", "A última que apertei vale"], ["neutral", "As duas se anulam"],
  ["first", "A 1ª sempre vence"], ["second", "A 2ª sempre vence"]];

function startAdvanced(type) {
  ui.adv = { type, keys: [], ids: ["", ""], priority: "last", ms: 200, hold: "", tap: "", id: "",
    shallow: 1.0, deep: 3.0, slots: [0, 1, 2, 3].map(() => ({ id: "", moments: [], hold: false })) };
  render();
}

/* What the physical key sends from the factory: the natural default for the new function. */
const factoryId = (i) => (S.defaultKeys[i].kind === "key" ? S.defaultKeys[i].id : "");

function pickAdvancedKey(i) {
  const a = ui.adv, wanted = ADVANCED[a.type].keys;
  if (factoryId(i) === "WakeUp") return toast("A tecla Fn não aceita função avançada.", true);
  if (S.advanced.some((x) => (x.keys || [x.key]).includes(i))) {
    return toast("Essa tecla já tem uma função avançada. Remova a antiga primeiro.", true);
  }
  if (a.keys.includes(i)) a.keys = a.keys.filter((k) => k !== i);
  else a.keys = a.keys.concat(i).slice(-wanted);
  a.ids = [0, 1].map((n) => (a.keys[n] === undefined ? "" : factoryId(a.keys[n])));
  a.id = a.tap = a.ids[0];
}

/* The item to send, or a sentence saying what is still missing. */
function buildAdvanced() {
  const a = ui.adv, need = ADVANCED[a.type].keys;
  if (a.keys.length < need) {
    return need === 2 ? `Clique em ${2 - a.keys.length} tecla(s) no desenho.` : "Clique na tecla no desenho.";
  }
  if (a.type === "socd") return { type: a.type, keys: a.keys, ids: a.ids, priority: a.priority };
  if (a.type === "rs") return { type: a.type, keys: a.keys, ids: a.ids };
  const key = a.keys[0];
  if (a.type === "mt") {
    if (!a.hold || !a.tap) return "Escolha o que faz ao segurar e ao tocar.";
    return { type: "mt", key, ms: a.ms, hold: a.hold, tap: a.tap };
  }
  if (a.type === "tgl") return a.id ? { type: "tgl", key, ms: a.ms, id: a.id } : "Escolha a tecla que vai ficar ligada.";
  const slots = a.slots.filter((s) => s.id && s.moments.length).map((s) => {
    const m = s.moments.slice().sort();
    return { id: s.id, spans: s.hold && m.length > 1 ? [[m[0], m[m.length - 1]]] : m.map((x) => [x, x]) };
  });
  if (!slots.length) return "Escolha pelo menos uma tecla e marque um momento.";
  if (a.deep <= a.shallow) return "O ponto do fundo precisa ser maior que o primeiro ponto.";
  return { type: "dks", key, shallow: a.shallow, deep: a.deep, slots };
}

function describeAdvanced(x) {
  if (x.type === "socd") {
    const p = PRIORITIES.find(([v]) => v === x.priority);
    return `${x.keys.map(printed).join(" + ")} — ${p ? p[1].toLowerCase() : ""}`;
  }
  if (x.type === "rs") return `${x.keys.map(printed).join(" + ")} — vale a mais funda`;
  if (x.type === "mt") return `${printed(x.key)} — toque: ${label(x.tap)} · segurar ${x.ms} ms: ${label(x.hold)}`;
  if (x.type === "tgl") return `${printed(x.key)} — toque liga/desliga ${label(x.id)}`;
  return `${printed(x.key)} — ${x.slots.map((s) => label(s.id)).join(", ")}`;
}

function advancedPanel() {
  const parts = [h("div", {}, h("h2", {}, "Teclas avançadas"),
    h("div", { class: "dim" }, "Funções especiais de teclado magnético. Escolha uma para ver o que faz."))];
  parts.push(h("div", { class: "cards" }, Object.entries(ADVANCED).map(([type, def]) =>
    button([h("b", {}, def.name), h("small", {}, def.short)], () => startAdvanced(type),
      { class: ui.adv && ui.adv.type === type ? "on" : "" }))));
  if (ui.adv) parts.push(advancedEditor());
  parts.push(h("h3", {}, "No teu teclado agora"));
  if (!S.advanced.length) parts.push(h("div", { class: "dim" }, "Nenhuma tecla avançada ainda."));
  S.advanced.forEach((x, n) => parts.push(h("div", { class: "item" },
    h("div", {}, h("b", {}, ADVANCED[x.type].name), h("div", { class: "dim small" }, describeAdvanced(x))),
    button("Remover", () => save("/api/advanced", { items: S.advanced.filter((_, k) => k !== n) }, "Removida ✓"), { class: "danger" }))));
  return parts;
}

function advancedEditor() {
  const a = ui.adv, def = ADVANCED[a.type];
  const redraw = (key) => (v) => { a[key] = v; render(); };
  const box = [explain(def.about)];
  if (a.type === "socd" || a.type === "rs") {
    box.push(h("div", {}, "Teclas escolhidas: ", h("b", {}, a.keys.map(printed).join(" e ") || "nenhuma")));
    if (a.type === "socd") {
      box.push(h("div", { class: "row" }, "Quando as duas estiverem apertadas:",
        segmented(PRIORITIES, a.priority, redraw("priority"))));
      box.push(h("div", { class: "explain warn" }, "Atenção: o CS2 expulsa da partida quem usa SOCD/Snap Tap nos servidores oficiais. Outros jogos podem ter regra parecida."));
    }
  } else {
    box.push(h("div", {}, "Tecla escolhida: ", h("b", {}, a.keys.length ? printed(a.keys[0]) : "nenhuma")));
  }
  if (a.type === "mt") {
    box.push(h("div", { class: "row" },
      h("label", { class: "field" }, "Toque rápido faz", keySelect(a.tap, redraw("tap"), TYPING_GROUPS.concat("Mouse"))),
      h("label", { class: "field" }, "Segurar faz", keySelect(a.hold, redraw("hold"), ["Modificadores"].concat(TYPING_GROUPS.filter((g) => g !== "Modificadores"), "Mouse")))));
    box.push(slider("Quanto tempo conta como “segurar”", null, a.ms, 50, 1000, 10, (v) => v + " ms", redraw("ms")));
  }
  if (a.type === "tgl") {
    box.push(h("label", { class: "field" }, "Tecla que fica ligada", keySelect(a.id, redraw("id"), TYPING_GROUPS.concat("Mouse"))));
    box.push(slider("Segurar mais que isso = funciona normal", null, a.ms, 50, 1000, 10, (v) => v + " ms", redraw("ms")));
  }
  if (a.type === "dks") {
    const step = S.info.step_mm, max = S.info.travel_max * step;
    box.push(h("div", { class: "cols" },
      slider("Primeiro ponto (leve)", null, a.shallow, step * 5, max - step, step, mm, redraw("shallow")),
      slider("Fundo", null, a.deep, step * 6, max, step, mm, redraw("deep"))));
    a.slots.forEach((slot, n) => box.push(h("div", { class: "row" },
      h("b", {}, n + 1 + "."), keySelect(slot.id, (v) => { slot.id = v; render(); }, TYPING_GROUPS.concat("Mouse"), "sem ação"),
      MOMENTS.map((text, m) => button(text, () => {
        slot.moments = slot.moments.includes(m) ? slot.moments.filter((x) => x !== m) : slot.moments.concat(m);
        render();
      }, { class: slot.moments.includes(m) ? "on" : "" })),
      slot.moments.length > 1 ? toggle("manter apertada do primeiro ao último", null, slot.hold, (v) => { slot.hold = v; render(); }) : null)));
  }
  const item = buildAdvanced();
  const ready = typeof item !== "string";
  box.push(h("div", { class: "row" },
    button("Salvar no teclado", async () => {
      if (await save("/api/advanced", { items: S.advanced.concat(item) })) { ui.adv = null; render(); }
    }, { class: "primary", disabled: !ready }),
    button("Cancelar", () => { ui.adv = null; render(); }),
    ready ? null : h("span", { class: "dim" }, item)));
  return h("div", { class: "box" }, box);
}

/* ---------------------------------------------------------------- tab: macros */
const FROM_BROWSER = { Backslash: "K42", IntlBackslash: "K45", IntlRo: "K56", ContextMenu: "App" };
let recordedAt = 0;
const held = new Set();

function record(event) {
  const m = ui.macro;
  if (!m || !m.recording) return;
  event.preventDefault();
  event.stopPropagation();
  const id = FROM_BROWSER[event.code] || event.code;
  const down = event.type === "keydown";
  if (!entry(id) || (down && held.has(id)) || (!down && !held.has(id))) return;
  down ? held.add(id) : held.delete(id);
  const now = performance.now();
  const last = m.events[m.events.length - 1];
  if (last) last.delay = Math.max(1, Math.min(65535, Math.round(now - recordedAt)));
  recordedAt = now;
  m.events.push({ id, down, delay: 1 });
  render();
}
window.addEventListener("keydown", record, true);
window.addEventListener("keyup", record, true);

function stopRecording() {
  const m = ui.macro;
  for (const id of held) m.events.push({ id, down: false, delay: 1 });
  held.clear();
  m.recording = false;
  render();
}

function saveMacro() {
  const m = ui.macro;
  const macros = S.macros.map((x) => ({ events: x.events }));
  while (macros.length <= m.index) macros.push({ events: [] });
  macros[m.index] = { events: m.events };
  return save("/api/macros", { macros });
}

function macrosPanel() {
  const used = S.macros.map((m, n) => [n, m]).filter(([, m]) => m.events.length);
  const free = S.macros.findIndex((m) => !m.events.length);
  const next = free === -1 ? S.macros.length : free;
  const parts = [h("div", { class: "head" },
    h("div", {}, h("h2", {}, "Macros"),
      h("div", { class: "dim" }, "Uma sequência de teclas gravada, que uma tecla só repete para você.")),
    ui.macro ? null : button("Nova macro", () => { ui.macro = { index: next, events: [], recording: false }; render(); }, { class: "primary" }))];
  const m = ui.macro;
  if (m) {
    parts.push(h("div", { class: "box" },
      h("b", {}, "Macro " + (m.index + 1)),
      explain(m.recording ? "Gravando: digite a sequência. Quando terminar, clique em Parar com o mouse."
        : "Clique em Gravar, digite a sequência, clique em Parar e depois em Salvar. Os tempos podem ser ajustados abaixo."),
      h("div", { class: "row" },
        m.recording ? button("■ Parar", stopRecording, { class: "primary" })
          : button("● Gravar", (e) => { e.target.blur(); m.events = []; m.recording = true; held.clear(); render(); }),
        m.recording ? h("span", { class: "rec" }, "● gravando") : null),
      h("div", { class: "events" }, m.events.map((ev, n) => h("div", { class: "item" },
        h("span", {}, (ev.down ? "↓ apertar " : "↑ soltar ") + label(ev.id)),
        h("span", { class: "row small dim" }, "esperar",
          h("input", { type: "number", min: 1, max: 65535, value: ev.delay, disabled: m.recording,
            onchange: (e) => { m.events[n].delay = Math.max(1, Math.min(65535, Number(e.target.value) || 1)); } }), "ms")))),
      h("div", { class: "row" },
        button("Salvar no teclado", async () => { if (await saveMacro()) { ui.macro = null; render(); } },
          { class: "primary", disabled: m.recording || !m.events.length }),
        button("Cancelar", () => { held.clear(); ui.macro = null; render(); }))));
  }
  if (!used.length && !m) parts.push(h("div", { class: "dim" }, "Nenhuma macro gravada."));
  used.forEach(([n, x]) => parts.push(h("div", { class: "item" },
    h("div", {}, h("b", {}, "Macro " + (n + 1)), h("div", { class: "dim small" },
      x.events.filter((e) => e.down).map((e) => short(e.id)).slice(0, 20).join(" "))),
    h("div", { class: "row" },
      button("Editar", () => { ui.macro = { index: n, events: x.events.map((e) => ({ ...e })), recording: false }; render(); }),
      confirmButton("Apagar", () => save("/api/macros", {
        macros: S.macros.map((y, k) => ({ events: k === n ? [] : y.events })),
      }, "Apagada ✓"))))));
  if (used.length) {
    parts.push(explain("Para usar: clique numa tecla no desenho, escolha o modo e a macro abaixo."), macroAssign());
  }
  return parts;
}

/* ---------------------------------------------------------------- tab: lights */
const QUICK = ["#ff0000", "#ff6400", "#ffff00", "#00ff00", "#00ffff", "#0000ff", "#ff00ff", "#ffffff"];
const GRADIENTS = [["#ec4899", "#ef4444"], ["#facc15", "#22c55e"], ["#22d3ee", "#3b82f6"], ["#86efac", "#fb923c"]];

function colorPicker(value, pick) {
  return h("div", { class: "row" },
    QUICK.map((c) => button("", () => pick(c), { class: "swatch" + (c === value ? " pick" : ""), style: "background:" + c, "aria-label": "cor " + c })),
    h("input", { type: "color", value, "aria-label": "outra cor", onchange: (e) => pick(e.target.value) }));
}

function lightsPanel() {
  const s = S.settings, mode = S.lightModes[s.mode] || S.lightModes[18], has = (c) => mode.controls.includes(c);
  const change = (changes) => save("/api/settings", { changes });
  const parts = [
    h("div", {}, h("h2", {}, "Iluminação"), h("div", { class: "dim" }, "Só aparecem os controles que funcionam no modo escolhido.")),
    h("div", { class: "choices" }, S.lightModes.map((m) => button(m.name, () => change({ mode: m.id }), { class: m.id === s.mode ? "on" : "" }))),
    explain(mode.about),
  ];
  const box = [];
  if (s.mode !== 18) {
    box.push(slider("Brilho", null, s.brightness, 0, S.info.light_max, 1, (v) => String(v), (v) => change({ brightness: v })));
  }
  if (has("speed")) box.push(slider("Velocidade", null, s.speed, 0, S.info.speed_max, 1, (v) => String(v), (v) => change({ speed: v })));
  if (has("direction")) {
    box.push(h("div", { class: "row" }, "Direção", segmented([[0, "Um lado"], [1, "Outro lado"]], s.direction, (v) => change({ direction: v }))));
  }
  if (has("color")) {
    box.push(toggle("Colorido (arco-íris)", "Desligue para usar uma cor só.", s.multicolor, (v) => change({ multicolor: v })));
    if (!s.multicolor) box.push(colorPicker(s.color, (c) => change({ color: c })));
  }
  if (has("gradient")) {
    box.push(h("div", { class: "row" }, "Degradê", GRADIENTS.map(([a, b], n) => button("", () => change({ gradient: n }), {
      class: "swatch" + (n === s.gradient ? " pick" : ""), style: `background:linear-gradient(90deg,${a},${b})`, "aria-label": "degradê " + (n + 1),
    }))));
  }
  if (has("perkey")) {
    box.push(h("div", {}, "1) Escolha a cor.  2) Clique nas teclas no desenho."));
    box.push(colorPicker(ui.paint, (c) => { ui.paint = c; render(); }));
    box.push(h("div", { class: "row" },
      button("Pintar todas", () => save("/api/colors", { keys: ALL_KEYS, color: ui.paint })),
      button("Pintar só WASD", () => save("/api/colors", { keys: [17, 31, 32, 33], color: ui.paint }))));
  }
  if (box.length) parts.push(h("div", { class: "box" }, box));
  return parts;
}

/* ---------------------------------------------------------------- tab: settings */
function settingsPanel() {
  const s = S.settings;
  const backup = h("select", { "aria-label": "backup" }, S.backups.map((n) => h("option", { value: n }, n.replace(".json", ""))));
  return [
    h("h2", {}, "Ajustes"),
    h("div", { class: "cols" },
      h("div", { class: "box" },
        toggle("Várias teclas ao mesmo tempo (anti-ghosting)", "Deixe ligado: o PC recebe todas as teclas que você apertar juntas.", s.nkro,
          (v) => save("/api/settings", { changes: { nkro: v } })),
        toggle("Bloquear a tecla Windows", "Evita sair do jogo sem querer.", s.winlock,
          (v) => save("/api/settings", { changes: { winlock: v } }))),
      h("div", { class: "box" },
        h("b", {}, "Backups"),
        h("div", { class: "dim small" }, "Uma cópia de tudo é salva sozinha antes da primeira mudança de cada vez que você abre o app."),
        h("div", { class: "row" }, button("Salvar backup agora", () => save("/api/backup", {}, "Backup salvo ✓"))),
        S.backups.length ? h("div", { class: "row" }, backup,
          confirmButton("Restaurar este", () => save("/api/restore", { name: backup.value }, "Backup restaurado ✓"))) : null),
      h("div", { class: "box" },
        h("b", {}, "Teclado"),
        h("div", { class: "dim small" }, `Pichau VirgoPro · firmware ${S.info.firmware} · ${S.info.key_count} teclas · curso ${mm(S.info.travel_max * S.info.step_mm)}`),
        h("div", { class: "dim small" }, "Atualização de firmware não existe aqui de propósito: se der errado o teclado para. Use o site oficial."),
        h("div", {}, button("Ler o teclado de novo", () => save("/api/reload", {}, "Atualizado ✓"))))),
  ];
}

/* ---------------------------------------------------------------- page */
const TABS = [["keys", "Teclas", keysPanel], ["travel", "Sensibilidade", travelPanel], ["advanced", "Avançadas", advancedPanel],
  ["macros", "Macros", macrosPanel], ["lights", "Luzes", lightsPanel], ["settings", "Ajustes", settingsPanel]];

async function setTab(tab) {
  if (ui.liveMode !== "off") await setLive("off");
  if (ui.macro) { held.clear(); ui.macro = null; }
  ui.tab = tab;
  ui.sel = [];
  ui.adv = null;
  render();
}

function render() {
  const on = S.connected;
  $("status").className = "pill glass" + (on ? " on" : "");
  $("statusText").textContent = on ? "Conectado" : "Desconectado";
  $("offline").hidden = on;
  $("stage").hidden = !on;
  $("panel").hidden = !on;
  $("tabs").hidden = !on;
  if (!on) {
    $("offlineText").textContent = (S.error ? S.error + ". " : "") + "Confira o cabo USB. O app tenta de novo sozinho.";
    return;
  }
  $("tabs").replaceChildren(...TABS.map(([id, text]) => button(text, () => setTab(id), { class: id === ui.tab ? "on" : "" })));
  drawBoard();
  $("panel").replaceChildren(...TABS.find(([id]) => id === ui.tab)[2]().flat());
}

window.addEventListener("pagehide", () => navigator.sendBeacon("/api/bye?t=" + TOKEN));
refresh();
/* Keeps the app alive while the window is open and notices unplugging. */
setInterval(async () => {
  if (ui.liveMode !== "off") return;
  try {
    const state = await api("/api/state");
    if (state.connected !== S.connected) { S = state; render(); }
  } catch {
    if (S.connected) { S = { connected: false, error: "O app foi fechado" }; render(); }
  }
}, 3000);
