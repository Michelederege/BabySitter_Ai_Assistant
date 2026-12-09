// BabySitter page. Every action goes to the Rust side; nothing leaves this PC from here.
const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args || {});
const listen = (ev, f) => T.event.listen(ev, (e) => f(e.payload));
const win = T.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

let S = { state: "off", settings: {}, speaking: false, thinking: false };
let lastReply = { heard: "", spoken: "", detail: "" };
let detailOpen = false;

// ---- sprites -------------------------------------------------------------------
const SPRITES = {
  off: [104, 5.2], working: [72, 3.6], on: [100, 5.0], listening: [60, 3.0], thinking: [72, 3.6],
  speaking: [56, 2.8], game: [68, 3.4], needs: [40, 2.0],
};
function setSprite(el, name, size) {
  const [frames, secs] = SPRITES[name] || SPRITES.off;
  if (el.dataset.sprite === name) return;
  el.dataset.sprite = name;
  el.style.backgroundImage = `url(assets/orb/frog-${name}.png)`;
  el.style.backgroundSize = `${frames * size}px ${size}px`;
  el.style.setProperty("--end", `-${frames * size}px`);
  el.style.animation = "none";
  void el.offsetWidth;
  el.style.animation = `strip ${secs}s steps(${frames}) infinite`;
}
const style = document.createElement("style");
style.textContent = "@keyframes strip { from { background-position: 0 0 } to { background-position: var(--end) 0 } } .sprite { background-repeat: no-repeat; }";
document.head.appendChild(style);

function face() {
  if (S.state === "error") return "needs";
  if (S.state === "starting" || S.busy) return "working";
  if (S.state === "game") return "game";
  if (S.speaking) return "speaking";
  if (S.thinking) return "thinking";
  return S.state === "on" ? "on" : "off";
}

// ---- state --------------------------------------------------------------------
const WORDS = { off: "Off", on: "On", starting: "Starting", game: "Game mode", error: "Needs you", stopping: "Stopping" };
function showState(state, message) {
  if (state) S.state = state;
  const word = WORDS[S.state] || S.state;
  $("pill").textContent = word;
  $("pill").className = "pill " + S.state;
  $("state-word").textContent = S.thinking ? "Thinking" : S.speaking ? "Speaking" : word;
  if (message) {
    // The banner keeps a short line; the full power-switch message is on This PC and in the bell.
    const short = { on: "Type, or ask anything. Answers stay on this PC.", off: "The AI is off. Nothing is listening.", game: "Game mode. The graphics card is free." }[S.state];
    $("state-cap").textContent = short || message;
    $("state-cap").title = message;
  }
  const btn = $("b-power");
  const label = $("power-label");
  if (S.state === "off" || S.state === "error") { label.textContent = "Turn the AI on"; btn.classList.remove("off-style"); }
  else if (S.state === "game") { label.textContent = "Load the brain again"; btn.classList.remove("off-style"); }
  else if (S.state === "starting" || S.busy) { label.textContent = "Starting…"; btn.classList.add("off-style"); }
  else if (!S.hearing) { label.textContent = listening ? "Listening… let go to send" : "Hold to talk"; btn.classList.remove("off-style"); }
  else { label.textContent = "Turn the AI off"; btn.classList.add("off-style"); }
  btn.title = S.state === "on" && !S.hearing ? "Hold while you speak (or hold Space when the typed line is empty). Turn the AI off from the On button at the top." : (S.state === "on" ? S.hearing : "");
  $("pill").title = S.state === "on" ? "Click to turn the AI off" : (S.state === "off" ? "Click to turn the AI on" : "");
  setSprite($("avatar"), face(), 58);
  document.querySelector(".hero").classList.toggle("dim", S.state === "off" || S.state === "game");
}

function showReply(r) {
  lastReply = r;
  $("heard").textContent = r.heard ? `You: ${r.heard}` : "You: nothing yet.";
  const sp = $("spoken");
  sp.classList.remove("streaming");
  sp.textContent = r.spoken || "";
  sizeSpoken();
  $("detail").textContent = r.detail || "";
  $("b-details").style.display = r.detail ? "" : "none";
  $("detail").classList.toggle("open", detailOpen && !!r.detail);
}

// Long answers get smaller type so they fit; short ones stay large like the Python app.
function sizeSpoken() {
  const sp = $("spoken"), n = sp.textContent.length;
  sp.classList.toggle("long", n > 180 && n <= 420);
  sp.classList.toggle("longer", n > 420);
}

function toast(text, ms = 6000) {
  const t = document.createElement("div");
  t.className = "toast";
  t.textContent = text;
  $("toasts").appendChild(t);
  setTimeout(() => t.remove(), ms);
}

// A small in-page dialog. buttons: [[label, value, primary?]]
function dialog(title, text, buttons, input) {
  return new Promise((resolve) => {
    $("dlg-title").textContent = title;
    $("dlg-text").textContent = text || "";
    const inp = $("dlg-input");
    inp.style.display = input !== undefined ? "block" : "none";
    inp.value = input || "";
    const row = $("dlg-buttons");
    row.innerHTML = "";
    const done = (v) => { $("dialog").classList.remove("open"); resolve(v); };
    for (const [label, value, primary] of buttons) {
      const b = document.createElement("button");
      b.className = "btn" + (primary ? " primary" : "");
      b.textContent = label;
      b.onclick = () => done(value === "@input" ? inp.value : value);
      row.appendChild(b);
    }
    inp.onkeydown = (e) => { if (e.key === "Enter") done(inp.value); if (e.key === "Escape") done(null); };
    $("dialog").classList.add("open");
    if (input !== undefined) setTimeout(() => inp.focus(), 30);
  });
}

// ---- navigation -----------------------------------------------------------------
function go(page) {
  document.querySelectorAll("#side .nav").forEach((n) => n.classList.toggle("active", n.dataset.page === page));
  document.querySelectorAll(".page").forEach((p) => p.classList.toggle("active", p.id === "page-" + page));
  refresh(page);
}
document.querySelectorAll("#side .nav").forEach((n) => (n.onclick = () => go(n.dataset.page)));
document.querySelectorAll("[data-go]").forEach((n) => (n.onclick = () => go(n.dataset.go)));

// ---- title bar ---------------------------------------------------------------------
$("b-min").onclick = () => win.minimize();
$("b-max").onclick = () => win.toggleMaximize();
$("b-close").onclick = () => win.hide();
$("b-stop").onclick = () => invoke("stop");
$("b-private").onclick = async () => {
  const now = !!S.settings.save_conversations;
  await invoke("set_setting", { key: "save_conversations", value: !now });
  toast(now ? "Private: conversations are not saved to History." : "Conversations are saved to History again, encrypted.");
};
$("b-bell").onclick = async () => {
  const st = await invoke("app_state");
  dialog("Lately", (st.history || []).slice(-12).join("\n") || "Nothing yet.", [["Close", null, true]]);
};

// ---- talk -----------------------------------------------------------------------
function send() {
  const v = $("typed").value.trim();
  if (!v) return;
  $("typed").value = "";
  invoke("send_line", { text: v });
}
$("b-send").onclick = send;
$("typed").addEventListener("keydown", (e) => { if (e.key === "Enter") send(); });
// ---- hold to talk ---------------------------------------------------------------------
let listening = false;
async function listenStart() {
  if (listening || S.state !== "on" || S.hearing) return;
  try {
    await invoke("listen_start");
    listening = true;
    $("b-power").classList.add("listening");
    showState(S.state, null);
  } catch (e) { toast(String(e)); }
}
function listenStop() {
  if (!listening) return;
  listening = false;
  $("b-power").classList.remove("listening");
  invoke("listen_stop");
  showState(S.state, null);
}
const holdBtn = $("b-power");
holdBtn.addEventListener("pointerdown", (e) => {
  if (S.state === "on" && !S.hearing) { holdBtn.setPointerCapture(e.pointerId); listenStart(); }
});
holdBtn.addEventListener("pointerup", listenStop);
holdBtn.addEventListener("pointercancel", listenStop);
window.addEventListener("blur", listenStop);
// Space on an empty typed line, or anywhere outside a text field, works like holding Talk.
const typing = (el) => el && (el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && el.type !== "checkbox" && el.type !== "radio" && el.type !== "range") || el.isContentEditable);
document.addEventListener("keydown", (e) => {
  if (e.code !== "Space" || e.repeat) return;
  const el = document.activeElement;
  if (typing(el) && !(el.id === "typed" && !el.value)) return;
  if (S.state !== "on" || S.hearing || document.querySelector(".page.active")?.id !== "page-talk") return;
  e.preventDefault();
  listenStart();
});
document.addEventListener("keyup", (e) => { if (e.code === "Space" && listening) { e.preventDefault(); listenStop(); } });
holdBtn.onclick = () => {
  if (S.state === "off" || S.state === "error") invoke("power", { action: "on" });
  else if (S.state === "game") invoke("power", { action: "wake" });
  else if (S.state === "on" && S.hearing) invoke("power", { action: "off" });
};
$("pill").onclick = () => {
  if (S.state === "on") invoke("power", { action: "off" });
  else if (S.state === "off" || S.state === "error") invoke("power", { action: "on" });
};
$("b-details").onclick = () => {
  detailOpen = !detailOpen;
  $("detail").classList.toggle("open", detailOpen && !!lastReply.detail);
  $("b-details").querySelector("span").textContent = detailOpen ? "Hide details" : "Show details";
};
$("b-pin").onclick = () => invoke("pin_reply");
$("b-copy").onclick = async () => {
  const text = [lastReply.spoken, lastReply.detail].filter(Boolean).join("\n\n");
  if (!text) { toast("Nothing to copy yet."); return; }
  toast((await invoke("copy_text", { text })) ? "Copied. Paste it anywhere with Ctrl+V." : "Couldn't reach the clipboard. Try again.");
};
$("b-copy-all").onclick = async () => {
  const n = await invoke("copy_conversation");
  toast(n ? `Copied the whole conversation (${n} ${n === 1 ? "answer" : "answers"}).` : "Nothing to copy yet.");
};
$("b-fresh").onclick = () => invoke("fresh_start");

// ---- board -------------------------------------------------------------------------
let pinFilter = "all";
let goalSel = null;
let reqSel = null;
document.querySelectorAll("#pin-filter .seg").forEach((b) => (b.onclick = () => {
  pinFilter = b.dataset.f;
  document.querySelectorAll("#pin-filter .seg").forEach((x) => x.classList.toggle("active", x === b));
  loadPins();
}));
function pinKind(p) {
  const k = (p.kind || "").toLowerCase();
  if (["note", "list", "reply", "fact", "picture"].includes(k)) return k;
  const lines = String(p.body || "").split("\n").map((l) => l.trim()).filter(Boolean);
  return lines.length >= 2 && lines.every((l) => /^(\d+\.?|-|•)/.test(l)) ? "list" : "note";
}
async function loadPins() {
  const pins = await invoke("list_items", { name: "pins.json" });
  $("pin-count").textContent = `What you pinned. ${pins.length} of 12.`;
  const shown = pins.filter((p) => pinFilter === "all" || pinKind(p) === pinFilter);
  $("pins").innerHTML = shown.map((p) => `<div class="pin"><div class="title">${esc(p.title || "Note")}</div>
    <div class="body selectable">${esc(p.body)}</div>
    <div class="foot"><span>${esc(pinKind(p))} · ${esc((p.pinned || "").replace("T", " "))}</span>
    <span><button class="link" data-copy="${esc(p.id)}">Copy</button><button class="link" data-unpin="${esc(p.id)}">Unpin</button></span></div></div>`).join("");
  $("pins-empty").style.display = pins.length ? "none" : "block";
  $("pins").querySelectorAll("[data-unpin]").forEach((b) => (b.onclick = () => invoke("list_remove", { name: "pins.json", id: b.dataset.unpin })));
  $("pins").querySelectorAll("[data-copy]").forEach((b) => (b.onclick = () => {
    const p = pins.find((x) => x.id === b.dataset.copy);
    if (p) invoke("copy_text", { text: p.body || "" }).then(() => toast("Copied."));
  }));
  const mini = pins.slice(-3).reverse();
  $("mini-pins").innerHTML = mini.length
    ? mini.map((p) => `<div class="mini-pin"><b>${esc(p.title || "Note")}</b>${esc(String(p.body || "").slice(0, 120))}</div>`).join("")
    : "Nothing is pinned yet.";
  $("mini-pins").className = mini.length ? "" : "hint";
}
$("b-addnote").onclick = async () => {
  const text = await dialog("Add a note", "It goes on the Board and stays on this PC.", [["Cancel", null], ["Add", "@input", true]], "");
  if (!text || !text.trim()) return;
  const first = text.trim().split("\n")[0].slice(0, 60);
  // Local time, like pins made by voice (toISOString would be UTC, hours off).
  const d = new Date(), two = (n) => String(n).padStart(2, "0");
  const pinned = `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}T${two(d.getHours())}:${two(d.getMinutes())}`;
  invoke("list_add", { name: "pins.json", fields: { title: first, body: text.trim(), kind: "note", pinned } })
    .catch((e) => toast(e));
};
let goalTotalShown = null;
async function loadGoals() {
  const [rows, total] = await Promise.all([invoke("goal_rows"), invoke("goal_count")]);
  $("goals").innerHTML = rows.length
    ? rows.map((r) => `<div class="item${r.done === "yes" ? " done" : ""}${goalSel === r.id ? " sel" : ""}" data-id="${esc(r.id)}"><span class="t">${esc(r.line)}</span></div>`).join("")
    : `<div class="empty">No goals yet.</div>`;
  $("goals").querySelectorAll(".item").forEach((el) => (el.onclick = () => { goalSel = el.dataset.id; loadGoals(); }));
  // The tally: a little bump when it goes up.
  $("goal-total").textContent = total;
  if (goalTotalShown !== null && total > goalTotalShown) {
    const t = $("goal-total").parentElement;
    t.classList.remove("bump"); void t.offsetWidth; t.classList.add("bump");
  }
  goalTotalShown = total;
  // The Talk page's short list: up to four open goals and the tally.
  const open = rows.filter((r) => r.done !== "yes");
  const shown = open.slice(0, 4).map((r) => `<div class="g">${esc(r.line)}</div>`).join("");
  const more = open.length > 4 ? `<div class="hint">and ${open.length - 4} more on the Board</div>` : "";
  const none = open.length ? "" : `<div class="hint">${rows.length ? "Every goal is done." : 'No goals yet. Say "add a goal".'}</div>`;
  $("mini-goals").innerHTML = shown + more + none + `<div class="tally"><b>${total}</b> goals completed</div>`;
}
$("b-goal-add").onclick = () => {
  const v = $("goal-in").value.trim();
  if (!v) return;
  $("goal-in").value = "";
  invoke("list_add", { name: "goals.json", fields: { text: v.charAt(0).toUpperCase() + v.slice(1), done: "" } });
};
$("goal-in").addEventListener("keydown", (e) => { if (e.key === "Enter") $("b-goal-add").click(); });
$("b-goal-done").onclick = async () => {
  if (!goalSel) { toast("Click a goal first, then Mark done."); return; }
  const total = await invoke("goal_complete", { id: goalSel }).catch((e) => { toast(String(e)); return null; });
  if (total == null) { toast("That goal is already done."); return; }
  toast(await invoke("goal_cheer", { total }));
};
$("b-goal-rm").onclick = () => { if (goalSel) { invoke("list_remove", { name: "goals.json", id: goalSel }); goalSel = null; } else toast("Pick a goal first."); };
async function loadRequests() {
  const lines = await invoke("request_lines");
  $("requests").innerHTML = lines.map((l, i) => `<div class="item${reqSel === i ? " sel" : ""}" data-i="${i}">${esc(l)}</div>`).join("");
  $("requests").querySelectorAll(".item").forEach((el) => (el.onclick = () => { reqSel = +el.dataset.i; loadRequests(); }));
}
$("b-req-rm").onclick = async () => {
  if (reqSel === null) { toast("Pick a request in the list first."); return; }
  toast(await invoke("request_remove", { number: reqSel + 1 }));
  reqSel = null;
};

// ---- today ------------------------------------------------------------------------
async function loadAgenda() {
  const d = new Date();
  $("today-date").textContent = d.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
  const rows = await invoke("reminder_lines");
  $("agenda").innerHTML = rows.length
    ? rows.map((r) => `<div class="item${r.fired ? " done" : ""}"><span class="t grow">${esc(r.line)}</span><button class="link x" data-rename="${esc(r.id)}" data-text="${esc(r.text || "")}">Rename</button><button class="link x" data-rm="${esc(r.id)}">Remove</button></div>`).join("")
    : `<div class="empty">No reminders yet. Say "remind me at 6 to stretch", or add one here.</div>`;
  $("agenda").querySelectorAll("[data-rm]").forEach((b) => (b.onclick = () => invoke("list_remove", { name: "schedule.json", id: b.dataset.rm })));
  $("agenda").querySelectorAll("[data-rename]").forEach((b) => (b.onclick = async () => {
    const v = await dialog("Rename the reminder", "This is what it says when it rings.", [["Cancel", null], ["Save", "@input", true]], b.dataset.text);
    if (v && v.trim()) invoke("list_update", { name: "schedule.json", id: b.dataset.rename, fields: { text: v.trim() } });
  }));
}
$("b-brief").onclick = () => { go("talk"); invoke("briefing"); };
$("b-timer10").onclick = () => invoke("start_timer", { seconds: 600 });
$("b-addrem").onclick = async () => {
  const v = await dialog("Add a reminder", 'Say it the way you would out loud, like "at 6 to stretch" or "in 20 minutes to check the oven".', [["Cancel", null], ["Add", "@input", true]], "");
  if (!v || !v.trim()) return;
  // Without a title BabySitter asks for one on the Talk page, so go there to answer it.
  if (!/\b(to|about)\b/i.test(v)) go("talk");
  invoke("send_line", { text: "remind me " + v.trim() });
};
$("b-inbox").onclick = () => invoke("inbox_check");

// ---- desk -------------------------------------------------------------------------
document.querySelectorAll("[data-ask]").forEach((b) => (b.onclick = () => {
  const t = $("paper").value.trim();
  if (!t) { toast("Paste some text first."); return; }
  go("talk");
  invoke("send_line", { text: b.dataset.ask + t });
}));
const askFrom = (box, prefix) => {
  const q = $(box).value.trim();
  if (!q) { toast("Type something first."); $(box).focus(); return; }
  go("talk");
  invoke("send_line", { text: prefix + q });
};
$("b-lookup").onclick = () => askFrom("lookup", "");
$("b-websearch").onclick = () => askFrom("lookup", "search the web for ");
$("lookup").addEventListener("keydown", (e) => { if (e.key === "Enter") $("b-lookup").click(); });
$("b-find").onclick = () => askFrom("findq", "find ");
$("findq").addEventListener("keydown", (e) => { if (e.key === "Enter") $("b-find").click(); });
document.querySelectorAll("[data-say]").forEach((b) => (b.onclick = () => { go("talk"); invoke("send_line", { text: b.dataset.say }); }));

// ---- memory -----------------------------------------------------------------------
document.querySelectorAll("#mem-tabs .seg").forEach((b) => (b.onclick = () => {
  document.querySelectorAll("#mem-tabs .seg").forEach((x) => x.classList.toggle("active", x === b));
  for (const t of ["about", "history", "journal"]) $("mem-" + t).style.display = b.dataset.t === t ? "block" : "none";
  if (b.dataset.t === "history") loadSessions();
  if (b.dataset.t === "journal") { loadJournal(0); journalButton(); }
}));
async function loadFacts() {
  const facts = await invoke("list_items", { name: "memory.json" });
  $("facts").innerHTML = facts.length
    ? facts.slice().reverse().map((f) => `<div class="item"><span class="t grow selectable">${esc(f.text)}</span><button class="link x" data-rm="${esc(f.id)}">Forget</button></div>`).join("")
    : `<div class="empty">Nothing is remembered yet.</div>`;
  $("facts").querySelectorAll("[data-rm]").forEach((b) => (b.onclick = () => invoke("list_remove", { name: "memory.json", id: b.dataset.rm })));
}
$("b-remember").onclick = () => {
  const v = $("fact-in").value.trim();
  if (!v) return;
  $("fact-in").value = "";
  invoke("list_add", { name: "memory.json", fields: { text: v } });
};
$("fact-in").addEventListener("keydown", (e) => { if (e.key === "Enter") $("b-remember").click(); });
$("b-fact-last").onclick = async () => {
  const facts = await invoke("list_items", { name: "memory.json" });
  if (!facts.length) { toast("Nothing to delete."); return; }
  invoke("list_remove", { name: "memory.json", id: facts[facts.length - 1].id });
};
$("b-weekly").onclick = () => { go("talk"); invoke("send_line", { text: "weekly review" }); };
let histTimer = null;
$("hist-q").addEventListener("input", () => { clearTimeout(histTimer); histTimer = setTimeout(loadSessions, 250); });
async function loadSessions() {
  const list = await invoke("sessions_list", { query: $("hist-q").value });
  $("sessions").innerHTML = list.length
    ? list.map((s) => `<div class="item" data-id="${esc(s.id)}" style="cursor:pointer; flex-direction:column; align-items:flex-start; gap:2px">
        <b>${esc((s.started || "").replace("T", " ").slice(0, 16))}</b><span class="hint">${esc(s.preview)} · ${s.turns} turn${s.turns === 1 ? "" : "s"}</span></div>`).join("")
    : `<div class="empty">No saved conversations.</div>`;
  $("sessions").querySelectorAll(".item").forEach((el) => (el.onclick = async () => {
    $("sessions").querySelectorAll(".item").forEach((x) => x.classList.toggle("sel", x === el));
    try {
      const rec = await invoke("session_load", { id: el.dataset.id });
      $("session-view").innerHTML = (rec.turns || []).map((t) => `<p><b>You:</b> ${esc(t.user)}</p><p><b>BabySitter:</b> ${esc(t.assistant)}</p>`).join("")
        + `<button class="btn danger" id="b-sdel">Delete this conversation</button>`;
      $("b-sdel").onclick = async () => {
        const ok = await dialog("Delete this conversation?", "It is removed from this PC. This can't be undone.", [["Cancel", false], ["Delete", true, true]]);
        if (ok) { await invoke("session_delete", { id: el.dataset.id }); $("session-view").innerHTML = '<span class="hint">Deleted.</span>'; }
      };
    } catch (e) { $("session-view").textContent = e; }
  }));
}
$("b-wipe").onclick = async () => {
  const ok = await dialog("Delete every saved conversation?", "All of History is removed from this PC. This can't be undone.", [["Cancel", false], ["Delete all", true, true]]);
  if (ok) toast(`Deleted ${await invoke("wipe_history")} conversations.`);
};
async function loadJournal(offset) {
  const d = await invoke("journal_day", { offset });
  $("journal").textContent = d.speech + (d.detail ? "\n\n" + d.detail : "");
}
document.querySelectorAll("[data-day]").forEach((b) => (b.onclick = () => loadJournal(+b.dataset.day)));
async function journalButton() {
  const st = await invoke("app_state");
  $("b-jpause").textContent = st.journal_paused ? "Resume the journal" : "Pause the journal";
  $("b-jpause").dataset.paused = st.journal_paused ? "1" : "";
}
$("b-jpause").onclick = async () => {
  await invoke("send_line", { text: $("b-jpause").dataset.paused ? "resume the journal" : "pause the journal" });
  setTimeout(journalButton, 300);
};

// ---- settings ------------------------------------------------------------------------
document.querySelectorAll("#snav .nav").forEach((n) => (n.onclick = () => {
  document.querySelectorAll("#snav .nav").forEach((x) => x.classList.toggle("active", x === n));
  document.querySelectorAll(".spane section").forEach((s) => s.classList.toggle("active", s.dataset.s === n.dataset.s));
  if (n.dataset.s === "pc") loadPc();
}));
async function setSetting(key, value) {
  try {
    const note = await invoke("set_setting", { key, value });
    if (note) toast(note);
    return true;
  } catch (e) { toast(String(e)); loadSettings(); return false; }
}
document.querySelectorAll("[data-set]").forEach((c) => (c.onchange = () => {
  setSetting(c.dataset.set, c.checked);
  if (c.dataset.set === "orb_always_on_top") invoke("show_orb", { show: c.checked });
}));
document.querySelectorAll("[data-set-text]").forEach((c) => (c.onchange = () => setSetting(c.dataset.setText, c.value.trim())));
function slider(id, out, key, fn) {
  $(id).oninput = () => ($(out).textContent = $(id).value);
  $(id).onchange = () => fn(+$(id).value);
}
slider("sl-speed", "v-speed", null, (v) => invoke("set_voice", { speed: v }));
slider("sl-follow", "v-follow", null, (v) => setSetting("followup_seconds", v));
slider("sl-pro", "v-pro", null, (v) => setSetting("proactivity", v));
slider("sl-ctx", "v-ctx", null, (v) => setSetting("context_tokens", v));
$("voice-pick").onchange = () => chooseVoice($("voice-pick").value);
$("voice-find").oninput = () => fillVoices();
$("hear-pick").onchange = () => setSetting("hearing_engine", $("hear-pick").value);
$("mic-pick").onchange = () => setSetting("microphone", $("mic-pick").value);
$("b-preview").onclick = () => invoke("speak_text", { text: "Fresh start, I kept the important bits." });
$("b-persona").onclick = () => {
  const n = $("persona-in").value.trim();
  invoke("send_line", { text: n ? "call yourself " + n : "be yourself" });
};
document.querySelectorAll("[data-rate]").forEach((b) => (b.onclick = async () => {
  try { $("rate-note").textContent = await invoke("rate_tone", { label: b.dataset.rate }); } catch (e) { $("rate-note").textContent = e; }
}));
$("b-game-add").onclick = async () => {
  const v = $("game-in").value.trim();
  if (!v) return;
  const list = (S.settings.game_processes || []).slice();
  if (!list.some((g) => g.toLowerCase() === v.toLowerCase())) list.push(v);
  $("game-in").value = "";
  await setSetting("game_processes", list);
};
$("b-folder").onclick = () => invoke("open_data_folder").catch((e) => toast(e));
$("b-report").onclick = async () => {
  const b = $("b-report");
  b.disabled = true;
  try { const p = await invoke("make_report"); toast("Report made: " + p.split(/[\\/]/).pop()); }
  catch (e) { toast(String(e)); }
  finally { b.disabled = false; }
};
$("b-quit").onclick = () => askQuit();

async function loadSettings() {
  const st = await invoke("app_state");
  S.settings = st.settings;
  const s = st.settings;
  document.querySelectorAll("[data-set]").forEach((c) => (c.checked = !!s[c.dataset.set]));
  document.querySelectorAll("[data-set-text]").forEach((c) => { if (document.activeElement !== c) c.value = s[c.dataset.setText] ?? ""; });
  $("b-private").classList.toggle("private-on", !s.save_conversations);
  $("sl-follow").value = s.followup_seconds; $("v-follow").textContent = s.followup_seconds;
  $("sl-pro").value = s.proactivity; $("v-pro").textContent = s.proactivity;
  $("sl-ctx").value = s.context_tokens || 8192; $("v-ctx").textContent = s.context_tokens || "auto";
  $("sl-speed").value = st.voice.speed; $("v-speed").textContent = st.voice.speed;
  $("persona-in").placeholder = st.persona ? `Now: ${st.persona}` : "Leave empty to be BabySitter";
  $("data-dir").textContent = st.data_dir;
  $("ver").textContent = st.version;
  $("modes").innerHTML = st.modes.map((m) => `<label class="mode${m.id === s.intelligence ? " sel" : ""}">
    <input type="radio" name="mode" value="${esc(m.id)}" ${m.id === s.intelligence ? "checked" : ""}>
    <div><b>${esc(m.label)}</b><div class="hint">${esc(m.summary)} About ${Math.round(m.vram_mib / 1024)} GB of video memory.</div></div></label>`).join("");
  $("modes").querySelectorAll("input").forEach((r) => (r.onchange = () => setSetting("intelligence", r.value)));
  $("games").innerHTML = (s.game_processes || []).map((g) => `<div class="item"><span class="grow">${esc(g)}</span><button class="link" data-g="${esc(g)}">Remove</button></div>`).join("")
    || `<div class="empty">No games listed.</div>`;
  $("games").querySelectorAll("[data-g]").forEach((b) => (b.onclick = () => setSetting("game_processes", (s.game_processes || []).filter((g) => g !== b.dataset.g))));
  VOICES = await invoke("voices");
  fillVoices();
  $("hear-pick").value = s.hearing_engine || "parakeet";
  $("hear-engine-note").textContent = VOICES.hearing_in_use ? `${VOICES.hearing_in_use === "moonshine" ? "Moonshine" : "Parakeet"} hears your questions now.` : "No hearing pack is on this PC yet. Download one below.";
  $("b-own-delete").disabled = !VOICES.own_ready;
  $("b-natural-setup").style.display = VOICES.natural_setup ? "none" : "";
  S.hearing = st.hearing;
  if (st.keyword_missing) $("keyword-note").textContent = st.keyword_missing;
  $("hear-note").textContent = st.hearing || "Hold Talk on the Talk page (or hold Space there) while you speak, then let go. Parakeet reads it on this PC.";
  const mics = await invoke("microphones");
  $("mic-pick").innerHTML = `<option value="">The Windows default microphone</option>` + mics.map((n) => `<option ${n === s.microphone ? "selected" : ""}>${esc(n)}</option>`).join("");
}

function gb(bytes) { return (bytes / 1024 ** 3).toFixed(1) + " GB"; }
let lastStatus = null;
async function loadPc() {
  const st = await invoke("app_state");
  const s = lastStatus || st.status;
  const rows = [];
  if (s) {
    rows.push(["Processor", `${Math.round(s.cpu_percent)} percent`]);
    rows.push(["Memory", `${gb(s.ram_used_bytes)} of ${gb(s.ram_total_bytes)}`]);
    rows.push(["Video memory", s.gpu ? `${s.gpu.used_mib.toLocaleString()} of ${s.gpu.total_mib.toLocaleString()} MB` : (s.gpu_error || "Not read yet")]);
    rows.push(["Ollama", s.port_open ? "Running" : "Not running"]);
    rows.push(["Loaded model", (s.models || []).map((m) => m.name).join(", ") || "None"]);
  }
  rows.push(["Brain", `${st.mode.label} (${st.mode.model})`]);
  $("pc-now").innerHTML = rows.map(([k, v]) => `<span class="hint">${esc(k)}</span><span>${esc(v)}</span>`).join("");
  $("pc-log").textContent = (st.history || []).slice(-12).join("\n");
}

// ---- quitting ------------------------------------------------------------------------
async function askQuit() {
  const r = await invoke("quit", { force: false });
  if (r === "ask") {
    const turnOff = !!S.settings.quit_turns_ai_off;
    const choice = turnOff ? "off" : await dialog("Quit BabySitter?", "The AI is still loaded. Turn it off first, so the graphics card is free?",
      [["Cancel", null], ["Leave it running", "leave"], ["Turn it off and quit", "off", true]]);
    if (choice === "off") { toast("Turning the AI off, then closing…"); invoke("quit", { force: true }); }
    else if (choice === "leave") invoke("quit_leave_running");
  } else if (r === "wait") {
    toast("Finishing what the power switch is doing, then closing…");
  }
}

// ---- refresh --------------------------------------------------------------------------
function refresh(what) {
  if (what === "talk" || what === "pins" || what === "board") loadPins();
  if (what === "talk" || what === "board" || what === "goals") loadGoals();
  if (what === "board" || what === "requests") loadRequests();
  if (what === "today" || what === "schedule") loadAgenda();
  if (what === "desk" || what === "sources") loadSources();
  if (what === "desk" || what === "sources" || what === "projnotes") loadProjectNotes();
  if (what === "desk" || what === "datasheets") loadDatasheets();
  if (what === "settings" || what === "programs") loadPrograms();
  if (what === "memory") { loadFacts(); }
  if (what === "history" && $("mem-history").style.display !== "none") loadSessions();
  if (what === "journal" && $("mem-journal").style.display !== "none") { loadJournal(0); journalButton(); }
  if (what === "settings" || what === "voice") loadSettings();
}

// ---- events from Rust ------------------------------------------------------------------
listen("state", (p) => showState(p.state, p.message));
listen("busy", (b) => { S.busy = b; showState(); });
listen("reply", (r) => showReply(r));
listen("piece", (p) => {
  $("heard").textContent = `You: ${p.heard}`;
  const sp = $("spoken");
  sp.classList.add("streaming");
  sp.textContent = p.text;
  sizeSpoken();
});
listen("phase", (p) => { $("phase").textContent = p.text; });
listen("thinking", (b) => { S.thinking = b; showState(); });
listen("speaking", (b) => { S.speaking = b; showState(); });
// The keyword listener's state, shown on the banner like the Qt app's "Say the keyword".
const KEYWORD_WORDS = {
  armed: () => `Say "${S.settings.keyword || "baby sitter"}", then your question.`,
  capturing: () => "Listening for your question…",
  restart: () => "The microphone stopped. Starting it again…",
  microphone: () => "Keyword listening stopped: the microphone isn't sending sound. Check it in Settings, Voice.",
  silent: () => "The microphone sends only silence. Pick another one in Settings, Voice.",
  error: () => "",
};
listen("keyword", (status) => {
  const words = (KEYWORD_WORDS[status] || (() => ""))();
  if (!words) return;
  if (status === "silent" || status === "microphone") toast(words);
  if (S.state === "on") { $("state-cap").textContent = words; $("state-cap").title = words; }
});
listen("countdown", (line) => { $("upnext").textContent = line || "No reminder is counting down."; });
listen("changed", (what) => refresh(what));
listen("notice", (t) => toast(t, 12000));
listen("notify", (p) => toast(`${p.title}: ${p.text}`, 15000));
listen("status", (s) => { lastStatus = s; if (document.querySelector('.spane section[data-s="pc"].active') && $("page-settings").classList.contains("active")) loadPc(); });
listen("quit_asked", () => askQuit());
listen("confirm_old_version", async (msg) => {
  const ok = await dialog("Ollama is older than expected", msg, [["Cancel", false], ["Start anyway", true, true]]);
  if (ok) invoke("power", { action: "on_anyway" });
});
// Ollama is already running (its own tray app started it). Ask once, then turn on with the answer.
listen("ollama_offer", async () => {
  const choice = await dialog("Ollama is already running",
    "Ollama's own tray app started it, so BabySitter's settings are not on: the this-PC-only address, the smaller memory cache, and cloud models off. Restart it under BabySitter so they apply? Using it as it is works, without them.",
    [["Cancel", null], ["Use it as it is", "use"], ["Restart it under BabySitter", "restart", true]]);
  if (choice === "restart") invoke("power", { action: "on_restart" });
  else if (choice === "use") invoke("power", { action: "on_use" });
});
listen("game_offer", async (game) => {
  const ok = await dialog("A game started", `${game} is running. Switch to Game mode so the graphics card is free?`, [["Not now", false], ["Game mode", true, true]]);
  if (ok) invoke("power", { action: "game" });
});
listen("reload_offered", (on) => { if (on) toast("The new brain size is used the next time the model loads. Turn the AI off and on to switch now."); });
// Off unloaded the models, but Ollama's own tray app is still running: close it, or leave it.
listen("tray_prompt", async (msg) => {
  const choice = await dialog("Ollama's tray app is running",
    msg + "\n\nLeave it running keeps that copy as it is. BabySitter's settings (this PC only, the smaller cache, cloud models off) do not apply to it.",
    [["Leave it running", "leave"], ["Close the tray app", "close", true]]);
  invoke("power", { action: choice === "close" ? "off_close" : "off_leave" });
});

// Escape stops talking; Ctrl+L focuses the typing line.
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !$("dialog").classList.contains("open")) invoke("stop");
  if (e.ctrlKey && e.key.toLowerCase() === "l") { e.preventDefault(); go("talk"); $("typed").focus(); }
});

// ---- start ----------------------------------------------------------------------------
(async () => {
  const st = await invoke("app_state");
  S.state = st.state; S.settings = st.settings; S.busy = st.busy; S.speaking = st.speaking; S.thinking = st.thinking; S.hearing = st.hearing;
  showState(st.state, null);
  showReply(st.reply);
  loadPins();
  loadGoals();
  loadSettings();
  if (st.settings.orb_always_on_top) invoke("show_orb", { show: true });
  $("typed").focus();
})();

// ---- Home Assistant token: encrypted on this PC, never shown again ----
async function homeTokenNote(r) {
  const res = r || (await invoke("home_token", { token: null }));
  $("home-note").textContent = res.saved ? "A token is saved, encrypted for your Windows user." : "No token saved.";
}
$("b-home-token").onclick = async () => {
  const box = $("home-token");
  try { await homeTokenNote(await invoke("home_token", { token: box.value.trim() || "x" })); box.value = ""; toast("Saved."); }
  catch (e) { toast(String(e)); }
};
$("b-home-forget").onclick = async () => { await homeTokenNote(await invoke("home_token", { token: "" })); toast("The token was removed."); };
homeTokenNote();

// ---- ScrapeCreators key, the same way ----
async function socialKeyNote(r) {
  const res = r || (await invoke("social_key", { key: null }));
  $("social-note").textContent = res.saved ? "A key is saved, encrypted for your Windows user." : "No key saved.";
}
$("b-social-key").onclick = async () => {
  const box = $("social-key");
  try { await socialKeyNote(await invoke("social_key", { key: box.value.trim() || "x" })); box.value = ""; toast("Saved."); }
  catch (e) { toast(String(e)); }
};
$("b-social-forget").onclick = async () => { await socialKeyNote(await invoke("social_key", { key: "" })); toast("The key was removed."); };
socialKeyNote();

// ---- model downloads: first click asks, second click starts ----
let packAsk = "";
async function showPacks() {
  const list = (await invoke("packs_status")).filter((p) => p.ready || ["kokoro", "parakeet", "moonshine", "silero", "supertonic"].includes(p.id));
  const box = $("packs");
  box.innerHTML = "";
  for (const p of list) {
    const row = document.createElement("div");
    row.className = "row";
    const name = document.createElement("span");
    name.textContent = `${p.label}, about ${p.size_mb} MB`;
    row.appendChild(name);
    if (p.ready) {
      const ok = document.createElement("span");
      ok.className = "hint";
      ok.textContent = "On this PC";
      row.appendChild(ok);
    } else {
      const b = document.createElement("button");
      b.className = "btn";
      b.id = "b-pack-" + p.id;
      b.textContent = packAsk === p.id ? "Yes, download it" : "Download";
      b.onclick = async () => {
        if (packAsk !== p.id) {
          packAsk = p.id;
          $("packs-note").textContent = `Download ${p.label} (about ${p.size_mb} MB)? Click again to start. Nothing about you is sent.`;
          showPacks();
          return;
        }
        packAsk = "";
        try { await invoke("download_pack", { id: p.id }); $("packs-note").textContent = `Downloading ${p.label}…`; }
        catch (e) { $("packs-note").textContent = String(e); }
      };
      row.appendChild(b);
    }
    box.appendChild(row);
  }
}
listen("pack_progress", (p) => { $("packs-note").textContent = `Downloading… ${p.percent}%`; });
listen("pack_done", async (p) => { $("packs-note").textContent = p.message; showPacks(); VOICES = await invoke("voices"); fillVoices(); });
showPacks();

// ---- voices ---------------------------------------------------------------------------
let VOICES = null;
function fillVoices() {
  const v = VOICES;
  if (!v) return;
  const cur = v.prefs.name;
  const q = $("voice-find").value.trim().toLowerCase();
  const match = (t) => !q || t.toLowerCase().includes(q);
  const rows = v.catalog.filter((r) => match(`${r.accent} ${r.name} ${r.engine}`) || r.name === cur);
  const kokoro = (v.natural || []).filter((n) => !rows.some((r) => r.name === n) && (match(n) || n === cur));
  const opt = (value, label) => `<option value="${esc(value)}" ${value === cur ? "selected" : ""}>${esc(label)}</option>`;
  const line = (r) => opt(r.name, `${r.accent} · ${r.name} · ${r.engine} · ${r.ready ? "on this PC" : "download first"}`);
  const win = (v.windows || []).filter((n) => match(`Windows ${n}`) || n === cur);
  $("voice-pick").innerHTML =
    `<optgroup label="Voices (${v.catalog.length + kokoro.length})">${rows.map(line).join("")}${kokoro.map((n) => opt(n, `Kokoro · ${n}`)).join("")}</optgroup>` +
    `<optgroup label="Windows voices">${win.map((n) => opt(n, `Windows · ${n}`)).join("")}</optgroup>`;
  const note = v.fallback_note ? ` ${v.fallback_note}` : "";
  $("voice-note").textContent = (v.natural_missing
    ? `${v.natural_missing} The Windows voice speaks until then.`
    : `Saved voice: ${cur}. It speaks while the AI is on; with the AI off, reminders use the Windows voice. Natural voices copy a narrator, or your own voice if you record it here; nobody else's.`) + note;
}

async function chooseVoice(name) {
  await invoke("set_voice", { name });
  const row = VOICES && VOICES.catalog.find((r) => r.name === name);
  VOICES = await invoke("voices");
  fillVoices();
  if (!row || row.ready) return;
  if (row.need === "own") {
    if (VOICES.natural_setup) recordOwn(); else offerNatural();
  } else if (row.need === "natural") {
    offerNatural();
  } else {
    const p = (await invoke("packs_status")).find((x) => x.id === row.need);
    if (!p) return;
    const ok = await dialog(`Download ${p.label}?`, `About ${p.size_mb} MB, once. It is checked against its fingerprint before it is kept. Until then the Windows voice speaks.`, [["Not now", false], ["Download", true, true]]);
    if (!ok) { $("packs-note").textContent = "Nothing was downloaded."; return; }
    try { await invoke("download_pack", { id: p.id }); $("packs-note").textContent = `Downloading ${p.label}…`; }
    catch (e) { $("packs-note").textContent = String(e); }
  }
}

async function offerNatural() {
  const ok = await dialog("Set up the natural voices?",
    "About 6 GB, once: PyTorch for your graphics card (about 2.5 GB), the Chatterbox voice model (3.2 GB, checked against its recorded hashes), and a short clip of each of 8 narrators (Linda Johnson of LJ Speech, public domain, and 7 Hi-Fi TTS readers, CC BY 4.0). While a natural voice is chosen, the AI runs on Low so both fit on the card.",
    [["Not now", false], ["Download about 6 GB", true, true]]);
  if (!ok) { $("own-note").textContent = "The natural voices were not set up. Nothing was downloaded."; return; }
  try { await invoke("natural_setup"); $("own-note").textContent = "Setting up the natural voices…"; }
  catch (e) { $("own-note").textContent = String(e); }
}
listen("natural_progress", (line) => { $("own-note").textContent = line; });
listen("natural_done", async (r) => { $("own-note").textContent = r.message; VOICES = await invoke("voices"); fillVoices(); showPacks(); loadSettings(); });

async function recordOwn() {
  const own = VOICES.own;
  const ok = await dialog("Record your voice?", own.consent, [["Not now", false], ["I agree, record my voice", true, true]]);
  if (!ok) { $("own-note").textContent = "Nothing was recorded."; return; }
  const go = await dialog("Read this aloud", `Press Start, then read at your normal pace:\n\n“${own.passage}”`, [["Cancel", false], ["Start", true, true]]);
  if (!go) { $("own-note").textContent = "Nothing was recorded."; return; }
  try { await invoke("record_own"); } catch (e) { $("own-note").textContent = String(e); return; }
  $("own-note").textContent = `Recording… read the passage. ${own.seconds} seconds left.`;
}
listen("own_progress", (left) => { $("own-note").textContent = `Recording… ${left} seconds left. “${VOICES.own.passage}”`; });
listen("own_done", async (r) => {
  $("own-note").textContent = r.ok ? r.message + (r.setup ? "" : " Speaking in it needs the natural voices set up first.") : r.message + " Nothing was saved. Your earlier recording, if any, is unchanged.";
  VOICES = await invoke("voices"); fillVoices(); loadSettings();
  if (r.ok && !r.setup) offerNatural();
});
$("b-own-record").onclick = () => recordOwn();
$("b-natural-setup").onclick = () => offerNatural();
$("b-own-delete").onclick = async () => {
  const ok = await dialog("Delete your voice?", "This deletes your voice recording from this PC. If it is the chosen voice, Kokoro speaks instead until you pick another or record again.", [["Keep it", false], ["Delete it", true, true]]);
  if (!ok) return;
  $("own-note").textContent = await invoke("delete_own");
  VOICES = await invoke("voices"); fillVoices(); loadSettings();
};

// ---- linked accounts -----------------------------------------------------------------
function showInbox(rows) {
  $("inbox").innerHTML = rows && rows.length
    ? rows.map((r) => `<div class="item"><span class="grow">${esc(r)}</span></div>`).join("")
    : `<div class="empty">Nothing read yet. Link an account on Settings, Accounts and home.</div>`;
}
async function loadAccounts() {
  const a = await invoke("accounts_status");
  $("g-client").value = a.google_client || "";
  $("g-status").textContent = [
    a.google ? "Google is signed in." : "Google is not signed in.",
    a.school ? "School Google is signed in." : "",
    a.google_client && !a.google_secret ? "Choose the client file again: its secret is not saved." : "",
  ].filter(Boolean).join(" ");
  $("b-g-out").disabled = !a.google; $("b-s-out").disabled = !a.school;
  if (document.activeElement !== $("ms-client")) $("ms-client").value = a.microsoft_client || "";
  $("ms-status").textContent = a.microsoft ? "Signed in to Microsoft. Outlook shows in Today." : "Not signed in to Microsoft.";
  $("b-ms-out").disabled = !a.microsoft;
  $("bb-status").textContent = a.blackboard ? "A Blackboard link is saved, encrypted on this PC." : "No Blackboard link saved.";
  $("b-bb-del").disabled = !a.blackboard;
  showInbox(a.rows);
}
const acct = (p) => p.then((m) => m && ($("acct-note").textContent = m)).catch((e) => ($("acct-note").textContent = String(e))).finally(loadAccounts);
$("b-g-file").onclick = () => $("g-file").click();
$("g-file").onchange = async () => {
  const f = $("g-file").files[0];
  $("g-file").value = "";
  if (f) acct(invoke("google_client_file", { text: await f.text() }));
};
$("b-g-in").onclick = () => acct(invoke("account_sign_in", { which: "google" }));
$("b-s-in").onclick = () => acct(invoke("account_sign_in", { which: "school" }));
$("b-ms-in").onclick = () => acct(invoke("account_sign_in", { which: "microsoft", clientId: $("ms-client").value.trim() }));
const signOut = async (which, label) => {
  const ok = await dialog(`Sign out of ${label}?`, "This deletes the saved sign-in from this PC. Mail and calendar checks for it stop until you sign in again.", [["Keep it", false], ["Sign out", true, true]]);
  if (ok) acct(invoke("account_sign_out", { which }));
};
$("b-g-out").onclick = () => signOut("google", "Google");
$("b-s-out").onclick = () => signOut("school", "school Google");
$("b-ms-out").onclick = () => signOut("microsoft", "Microsoft");
$("b-bb-save").onclick = () => { const u = $("bb-url").value.trim(); $("bb-url").value = ""; if (u) acct(invoke("blackboard_save", { url: u })); };
$("b-bb-del").onclick = () => acct(invoke("blackboard_delete"));
$("b-show-inbox").onclick = () => invoke("inbox_check");
listen("inbox", (rows) => showInbox(rows));
listen("accounts_note", (t) => { $("acct-note").textContent = t; });
listen("changed", (w) => { if (w === "accounts" || w === "settings") loadAccounts(); });
loadAccounts();

// ---- updates ---------------------------------------------------------------------------
let UPDATE = null;
async function checkUpdates() {
  $("upd-note").textContent = "Checking for updates…";
  $("b-upd-go").style.display = "none";
  try {
    UPDATE = await invoke("update_check");
    $("upd-note").textContent = UPDATE.summary;
    $("b-upd-go").style.display = UPDATE.can_install ? "" : "none";
  } catch (e) { $("upd-note").textContent = String(e); }
  return UPDATE;
}
async function installUpdate() {
  if (!UPDATE || !UPDATE.can_install) return;
  const ok = await dialog(`Update to ${UPDATE.target}?`, UPDATE.confirm, [["Not now", false], ["Update and restart", true, true]]);
  if (!ok) { $("upd-note").textContent = "Nothing was changed."; return; }
  try { await invoke("update_install"); $("upd-note").textContent = "Updating…"; } catch (e) { $("upd-note").textContent = String(e); }
}
$("b-upd-check").onclick = () => checkUpdates();
$("b-upd-go").onclick = () => installUpdate();
listen("update_progress", (t) => { $("upd-note").textContent = t; });
listen("update_offer", async () => {
  go("settings"); document.querySelector('#snav [data-s=updates]').click();
  const plan = await checkUpdates();
  if (plan && plan.can_install) installUpdate();
});

// ---- sources (Desk) ---------------------------------------------------------------------
let srcStylesSet = false;
async function loadSources() {
  const o = await invoke("sources_overview");
  const sel = $("src-project");
  sel.innerHTML = o.projects.map((p) => `<option value="${esc(p.name)}"${p.name === o.current ? " selected" : ""}>${esc(p.name)} (${p.count})</option>`).join("");
  if (!srcStylesSet) {
    $("src-style").innerHTML = o.styles.map(([k, n]) => `<option value="${esc(k)}">${esc(n)}</option>`).join("");
    srcStylesSet = true;
  }
  const rows = await invoke("sources_in", { project: o.current, style: $("src-style").value || "mla" });
  $("src-list").innerHTML = rows.length
    ? rows.map((r) => `<div class="src"><div class="body"><div class="cite selectable">${r.html}</div>${r.question ? `<div class="used">Used for: ${esc(r.question)}</div>` : ""}</div>
        <div class="acts"><button class="btn" data-src-copy="${esc(r.id)}">Copy</button><button class="btn" data-src-rm="${esc(r.id)}">Remove</button></div></div>`).join("")
    : `<div class="empty">No sources in ${esc(o.current)} yet. Cite a page or look something up, then say "save that citation".</div>`;
  $("src-list").querySelectorAll("[data-src-copy]").forEach((b) => (b.onclick = async () => toast(await invoke("source_copy", { id: b.dataset.srcCopy, style: $("src-style").value }))));
  $("src-list").querySelectorAll("[data-src-rm]").forEach((b) => (b.onclick = () => invoke("source_remove", { id: b.dataset.srcRm })));
}
$("src-project").onchange = () => invoke("source_set_project", { name: $("src-project").value });
$("src-style").onchange = () => loadSources();
$("b-src-new").onclick = async () => {
  const v = await dialog("New project", 'A name for it, like "History paper". Citations you save go there.', [["Cancel", null], ["Create", "@input", true]], "");
  if (v && v.trim()) invoke("source_set_project", { name: v.trim() });
};
// ---- project notes (Desk) -------------------------------------------------------------
async function loadProjectNotes() {
  const o = await invoke("project_notes");
  $("pn-project").textContent = "For " + o.project;
  $("pn-list").innerHTML = o.notes.length
    ? o.notes.map((n) => `<div class="src"><div class="body"><div class="cite selectable">${esc(n.text)}</div></div><div class="acts"><button class="btn" data-pn-rm="${esc(n.id)}">Remove</button></div></div>`).join("")
    : `<div class="empty">No notes for ${esc(o.project)} yet.</div>`;
  $("pn-list").querySelectorAll("[data-pn-rm]").forEach((b) => (b.onclick = () => invoke("project_note_remove", { id: b.dataset.pnRm })));
}
const addProjectNote = async () => {
  const t = $("pn-in").value.trim();
  if (!t) return;
  try { await invoke("project_note_add", { text: t }); $("pn-in").value = ""; } catch (e) { toast(String(e)); }
};
$("b-pn-add").onclick = addProjectNote;
$("pn-in").onkeydown = (e) => { if (e.key === "Enter") addProjectNote(); };
// ---- datasheets (Desk) -----------------------------------------------------------------
async function loadDatasheets() {
  const rows = await invoke("datasheets_list");
  $("ds-list").innerHTML = rows.length
    ? rows.map((r) => `<div class="src"><div class="body"><div class="cite">${esc(r.name)}</div><div class="used">${esc(r.words)} words</div></div><div class="acts"><button class="btn" data-ds-rm="${esc(r.id)}">Remove</button></div></div>`).join("")
    : `<div class="empty">No datasheets yet.</div>`;
  $("ds-list").querySelectorAll("[data-ds-rm]").forEach((b) => (b.onclick = () => invoke("datasheet_remove", { id: b.dataset.dsRm })));
}
$("b-ds-add").onclick = () => $("ds-file").click();
$("ds-file").onchange = () => {
  const f = $("ds-file").files[0];
  $("ds-file").value = "";
  if (!f) return;
  const r = new FileReader();
  r.onload = async () => {
    const b = $("b-ds-add");
    b.disabled = true; b.textContent = "Reading…";
    try { toast(await invoke("datasheet_add", { name: f.name, data: String(r.result).split(",")[1] || "" })); }
    catch (e) { toast(String(e)); }
    finally { b.disabled = false; b.textContent = "Add a datasheet"; }
  };
  r.readAsDataURL(f);
};
// ---- board check (Desk) ----------------------------------------------------------------
$("b-board").onclick = () => $("board-file").click();
$("board-file").onchange = async () => {
  const f = $("board-file").files[0];
  $("board-file").value = "";
  if (!f) return;
  const b = $("b-board");
  b.disabled = true; b.textContent = "Checking…";
  try { await invoke("board_check", { name: f.name, text: await f.text() }); go("talk"); }
  catch (e) { toast(String(e)); }
  finally { b.disabled = false; b.textContent = "Pick a board file"; }
};
// ---- programs BabySitter can open (Settings, This PC) ---------------------------------------
async function loadPrograms() {
  const rows = await invoke("programs_list");
  $("prog-list").innerHTML = rows.length
    ? rows.map((r) => `<div class="src"><div class="body"><div class="cite">${esc(r.name)}</div><div class="used mono">${esc(r.path)}</div></div><div class="acts"><button class="btn" data-prog-open="${esc(r.id)}">Open</button><button class="btn" data-prog-rm="${esc(r.id)}">Remove</button></div></div>`).join("")
    : `<div class="empty">No programs yet.</div>`;
  $("prog-list").querySelectorAll("[data-prog-open]").forEach((b) => (b.onclick = () => invoke("program_open", { id: b.dataset.progOpen }).catch((e) => toast(String(e)))));
  $("prog-list").querySelectorAll("[data-prog-rm]").forEach((b) => (b.onclick = () => invoke("program_remove", { id: b.dataset.progRm })));
}
$("b-prog-add").onclick = async () => {
  try { toast(await invoke("program_add", { name: $("prog-name").value, path: $("prog-path").value })); $("prog-name").value = ""; $("prog-path").value = ""; }
  catch (e) { toast(String(e)); }
};
$("b-src-works").onclick = async () => toast(await invoke("works_cited_copy", { project: $("src-project").value, style: $("src-style").value }));


// ---- glitch report: the last few replies and which AI answered each, saved on this PC ----
$("b-glitch").onclick = async () => {
  const note = await dialog("Report a glitch",
    "What went wrong? (You can leave it empty.) The last few replies, and which AI answered each, are saved in a file on this PC so the glitch can be found and fixed. Nothing is sent anywhere.",
    [["Cancel", null], ["Save the report", "@input", true]], "");
  if (note === null) return;
  try {
    const r = await invoke("glitch_report", { note });
    const what = r.count === 1 ? "the last reply" : `the last ${r.count} replies`;
    const go = await dialog("Glitch report saved", `Saved with ${what}:\n${r.path}`, [["Show the folder", "open"], ["Close", null, true]]);
    if (go === "open") invoke("open_reports");
  } catch (e) { toast(String(e)); }
};
$("b-reports-open").onclick = () => invoke("open_reports");
