// The page of ZDM Server. Everything that comes from people or their computers is put in as text, never as HTML.

const KEY = "zdm-page-key";
// On the server itself the key goes with the tab: another program could take this port once the server has ended.
// Elsewhere https and another sign-in stand before the page, and the browser remembers it.
const HERE = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);
const store = HERE ? sessionStorage : localStorage;
// The key stands behind the # of the address, which no browser sends anywhere. It leaves the address at once.
if (location.hash.length > 20) {
  store.setItem(KEY, location.hash.slice(1));
  history.replaceState(null, "", "/");
}
const key = () => store.getItem(KEY) ?? "";

const ICONS = {
  home: "M4 11l8-7 8 7v9h-5v-6H9v6H4z",
  folder: "M3 6h6l2 2h10v11H3z",
  user: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8M4 21c0-5 4-7 8-7s8 2 8 7",
  list: "M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01",
  gear: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6M19 12l2-1-1-3-2 .3-1.300-1.300.3-2-3-1-1 2h-2l-1-2-3 1 .3 2L6 8.300 4 8l-1 3 2 1v2l-2 1 1 3 2-.3L7.300 19l-.3 2 3 1 1-2h2l1 2 3-1-.3-2 1.300-1.300 2 .3 1-3-2-1z",
  plus: "M12 5v14M5 12h14",
  down: "M12 4v11M7 11l5 5 5-5M5 20h14",
  pause: "M8 5v14M16 5v14",
  play: "M7 5l12 7-12 7z",
  file: "M6 3h8l5 5v13H6zM14 3v5h5",
  right: "M9 6l6 6-6 6",
  open: "M6 9l6 6 6-6",
  check: "M5 12.500l4.500 4.500L19 7.500",
  warn: "M12 4l9.500 16h-19zM12 10v4M12 17h.01",
  close: "M6 6l12 12M18 6L6 18",
  trash: "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13",
  copy: "M9 9h11v11H9zM5 15H4V4h11v1",
  shield: "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6z",
  lock: "M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3",
  timer: "M12 8v5l3 2M12 21a8 8 0 1 0 0-16 8 8 0 0 0 0 16M9 2h6",
  server: "M4 4h16v7H4zM4 13h16v7H4zM8 7.500h.01M8 16.500h.01",
  key: "M3 7h18v10H3zM7 11h.01M11 11h.01M15 11h.01M8 14h8",
};
const icon = (name, px = 15) => {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const set = { width: px, height: px, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": 1.7, "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true" };
  for (const [name, value] of Object.entries(set)) svg.setAttribute(name, value);
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", ICONS[name]);
  svg.append(path);
  return svg;
};

/** Makes one element. `on…` listens, the rest are attributes. */
const h = (tag, set = {}, ...inside) => {
  const [name, ...classes] = tag.split(".");
  const one = document.createElement(name || "div");
  one.className = classes.join(" ");
  for (const [name, value] of Object.entries(set)) {
    if (name.startsWith("on")) one.addEventListener(name.slice(2), value);
    else if (value === true) one.setAttribute(name, "");
    else if (value !== false && value != null) one.setAttribute(name, value);
  }
  one.append(...inside.flat(9).filter((x) => x != null && x !== false));
  return one;
};

let state = null;
let log = [];
let place = { page: "downloads" };

const ask = async (path, body) => {
  const set = { headers: { "x-zdm-key": key() } };
  if (body) Object.assign(set, { method: "POST", body: JSON.stringify(body) }), (set.headers["content-type"] = "application/json");
  const answer = await fetch(path, set);
  if (answer.status === 401) throw new NoKey();
  if (answer.status === 409) throw new Error(await answer.text());
  if (!answer.ok) throw new Error("The server didn’t understand this. Load the page again.");
  return answer.json();
};
class NoKey extends Error {}

const say = (words) => {
  document.querySelector(".toast")?.remove();
  document.querySelector(".refused")?.remove();
  // A dialog lies above everything else, so it has to be said in there.
  const open = document.querySelector("dialog[open] .ft");
  if (open) return open.before(h("p.sm.warn.refused", { role: "alert" }, words));
  const toast = h(".toast", { role: "status" }, h("span", {}, words), h("button.btn.ic.q.sm", { "aria-label": "Close", onclick: () => toast.remove() }, icon("close")));
  document.body.append(toast);
  setTimeout(() => toast.remove(), 8000);
};
const failed = (why) => {
  if (why instanceof NoKey) return stop();
  say(why instanceof TypeError ? "The server doesn’t answer." : why.message);
};

/** Starts over, so that nothing that is still on its way shows anything. The key that was refused is said to be wrong. */
const stop = () => (state ? location.reload() : locked());

const load = async () => {
  state = await ask("api/all");
  if (place.page === "log" || place.page === "home") log = await ask("api/log");
};
const show = async (to) => {
  if (to) place = to;
  try {
    await load();
    draw();
  } catch (why) {
    failed(why);
  }
};
/** Orders something, and shows how it is afterwards. */
const order = async (body) => {
  try {
    const done = await ask("api/do", body);
    document.querySelector(".toast")?.remove();
    await load();
    draw();
    return done;
  } catch (why) {
    failed(why);
    if (state) draw();
    return null;
  }
};

// ---- words ----

const size = (bytes) => {
  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  let at = 0;
  while (bytes >= 1000 && at < units.length - 1) (bytes /= 1000), at++;
  return `${bytes.toFixed(at < 3 || bytes >= 100 ? 0 : 1)} ${units[at]}`;
};
const time = (seconds) => new Date(seconds * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
const and = (all) => (all.length < 2 ? all.join("") : `${all.slice(0, -1).join(", ")} and ${all.at(-1)}`);
const connected = (person) => state.here.filter((h) => h.person === person.id);
const rightOf = (person, folder) => (person.owner ? "write" : person.rights[folder.id] ?? null);
const sees = (person) => {
  if (person.owner) return "Everything";
  return state.folders.filter((f) => rightOf(person, f)).map((f) => f.name).join(", ") || "Nothing yet";
};
const loginOf = (name) => name.normalize("NFD").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 32);

// ---- pieces ----

const button = (words, press, set = {}) => h(`button.btn${set.kind ? "." + set.kind : ""}`, { type: "button", onclick: press, disabled: set.off }, set.icon && icon(set.icon), words);
const field = (label, input, below) => h("label.col.gap6", {}, h("span.sm.f2", {}, label), h("span.fld", {}, input), below && h("span.xs.f3", {}, below));
const status = (kind, name, words) => h(`span.st.${kind}`, {}, icon(name, 14), words);
const titled = (title, ...inside) => h("section.p", {}, h("h2.h2", {}, title), ...inside);
const line = (glyph, title, sub, ...end) => h(".li.set", {}, glyph && icon(glyph, 16), h(".x", {}, h("p.words", {}, title), sub && h("p.xs.f3.words", {}, sub)), ...end);
const choice = (label, options, now, choose, off) =>
  h(".seg", { role: "group", "aria-label": label }, options.map(([value, words]) => h(`button${value === now ? ".on" : ""}`, { type: "button", "aria-pressed": value === now, disabled: off, onclick: () => choose(value) }, words)));
const RIGHTS = [[null, "Hidden"], ["read", "Read"], ["write", "Read and write"]];
const toggle = (label, on, change, off) => h("input.sw", { type: "checkbox", role: "switch", "aria-label": label, checked: on, disabled: off, onchange: (e) => change(e.target.checked) });
const copy = (words) =>
  button("Copy", async (e) => {
    const press = e.currentTarget;
    try {
      await navigator.clipboard.writeText(words);
    } catch {
      // Only pages over https, or on this computer, may do that by themselves.
      const field = h("textarea", {}, words);
      press.after(field);
      field.select();
      document.execCommand("copy");
      field.remove();
    }
    press.lastChild.textContent = "Copied";
  }, { kind: "sm", icon: "copy" });

const dialog = (title, sub, ...inside) => {
  const box = h("dialog", { "aria-label": title, onclose: () => box.remove() });
  const close = h("button.btn.ic.q.sm", { type: "button", "aria-label": "Close", onclick: () => box.close() }, icon("close"));
  box.append(h(".dlg", {}, h(".row.top", {}, h(".grow1", {}, h("h1.h2.title", {}, title), sub && h("p.f2.under", {}, sub)), close), ...inside));
  document.body.append(box);
  box.showModal();
  return box;
};
const sure = (title, words, press, act) => {
  const box = dialog(title, words, h(".ft", {}, button("Cancel", () => box.close()), button(press, () => (box.close(), act()), { kind: "dan" })));
};

// ---- dialogs ----

const addPerson = () => {
  const rights = {};
  let login = "", touched = false;
  const name = h("input", { type: "text", maxlength: 100, autocomplete: "off", oninput: () => { if (!touched) sign.value = loginOf(name.value); } });
  const sign = h("input", { type: "text", maxlength: 32, autocomplete: "off", spellcheck: "false", oninput: () => { touched = true; } });
  const folders = h(".box");
  const drawFolders = () => folders.replaceChildren(...state.folders.map((f) => h(".li", {}, icon("folder", 16), h(".x", {}, h("p", {}, f.name)), choice(f.name, RIGHTS, rights[f.id] ?? null, (right) => { rights[f.id] = right; drawFolders(); }))));
  drawFolders();
  const add = async () => {
    login = sign.value;
    const given = Object.entries(rights).filter(([, right]) => right).map(([id, right]) => [Number(id), right]);
    const done = await order({ what: "add-person", name: name.value.trim(), login, rights: given });
    if (!done) return;
    box.close();
    invite(state.people.find((p) => p.id === done.id));
  };
  const box = dialog("Add someone", null,
    h(".half", {}, field("Name", name), field("Signs in as", sign)),
    state.folders.length > 0 && h(".col.gap6", {}, h("span.sm.f2", {}, "Folders"), folders),
    h(".ft", {}, button("Cancel", () => box.close()), button("Make the invitation", add, { kind: "pri" })));
};

// Opened on the server itself or through a tunnel, the page can't tell how others reach the server.
const lost = () => HERE && !state.address && h("p.sm.warn", {}, "This address only works on the server itself. First write in the settings how people reach it.");

const invite = async (person) => {
  const done = await order({ what: "invite", person: person.id });
  if (!done) return;
  const gets = state.folders.filter((f) => !person.owner && rightOf(person, f)).map((f) => `${f.name} ${rightOf(person, f) === "read" ? "to read" : "to read and write"}`);
  const box = dialog(`Send this to ${person.name}`, person.owner ? "The owner sees everything." : gets.length ? `${person.name} gets ${and(gets)}.` : `${person.name} sees nothing yet.`,
    h(".col.gap6", {}, h("span.sm.f2", {}, "In ZDM: Servers, Add a server, ZDM Server. Paste it there."), h(".code", {}, h("span.words", {}, done.code), copy(done.code)), h("span.xs.f3", {}, "Works once, for 7 days. Send it so that nobody else reads it.")),
    lost(),
    h(".ft", {}, button("Done", () => box.close(), { kind: "pri" })));
};

const givePassword = async (person) => {
  const done = await order({ what: "password", person: person.id, on: true });
  if (!done) return;
  const row = (label, words) => h(".li", {}, h(".x", {}, h("p", {}, label)), h("span.mono.sm.words", {}, words), copy(words));
  const box = dialog(`For ${person.name}’s FileZilla`, "The password is shown only now.",
    h(".box", {}, row("Host", `sftp://${state.address || location.hostname}`), row("Port", String(state.sftpPort)), row("User", person.login), row("Password", done.password)),
    lost(),
    !state.passwords && h("p.sm.warn", {}, "FileZilla can’t connect yet: switch it on in the settings."),
    h(".ft", {}, button("Done", () => box.close(), { kind: "pri" })));
};

const shareFolder = async () => {
  // Where the owner looks, the folder they have chosen there, and whether they gave it a name of their own.
  let at = null, chosen = null, named = false, asked = 0;
  const way = h("nav.crumb.way", { "aria-label": "Where you are" });
  const list = h(".box.browse", { role: "group", "aria-label": "Folders on the server" });
  const name = h("input", { type: "text", maxlength: 100, autocomplete: "off", placeholder: "Choose a folder first", oninput: () => { named = name.value.trim() !== ""; fit(); } });
  const pathOf = (one) => `${at.path === "/" ? "" : at.path}/${one.name}`;
  const fit = () => { press.disabled = !chosen || !name.value.trim(); };
  const choose = (one) => {
    chosen = one;
    if (!named) name.value = one?.name ?? "";
    for (const row of list.querySelectorAll(".li")) {
      const on = row.firstChild.textContent === one?.name;
      row.classList.toggle("on", on);
      row.firstChild.setAttribute("aria-pressed", on);
    }
    fit();
  };
  const open = async (path) => {
    const mine = ++asked;
    try {
      const found = await ask("api/folders", { path });
      // Somebody was faster than the server.
      if (mine !== asked) return;
      at = found;
    } catch (why) {
      return failed(why);
    }
    document.querySelector(".refused")?.remove();
    const parts = at.path.split("/").filter(Boolean);
    const step = (words, path, last) => (last ? h("b.words", {}, words) : h("button", { type: "button", onclick: () => open(path) }, words));
    way.replaceChildren(icon("server", 14), step("This server", "/", !parts.length), ...parts.flatMap((part, i) => [icon("right", 12), step(part, `/${parts.slice(0, i + 1).join("/")}`, i === parts.length - 1)]));
    list.replaceChildren(...at.folders.map(row), at.folders.length ? "" : h("p.f3.sm.none", {}, "No folder in here that you can share."));
    list.scrollTop = 0;
    choose(null);
    if (path) (list.querySelector("button:enabled") ?? way.querySelector("button"))?.focus();
  };
  const row = (one) => {
    const into = () => open(pathOf(one));
    const free = one.may && !one.shared;
    return h(".li", {},
      h("button.one", { type: "button", "aria-pressed": free ? "false" : null, disabled: !one.opens, onclick: free ? () => choose(one) : into, ondblclick: free ? into : null }, icon(one.opens ? "folder" : "lock", 17), h("span.words", {}, one.name)),
      one.shared && status("good", "check", "Shared"), !one.opens && h("span.xs.f3", {}, "Closed to ZDM Server"),
      one.opens && h("button.btn.ic.q.sm", { type: "button", "aria-label": `Open ${one.name}`, title: "Open", onclick: into }, icon("right")));
  };
  const share = async () => {
    if (await order({ what: "share", name: name.value.trim(), path: pathOf(chosen) })) box.close();
  };
  const press = button("Share", share, { kind: "pri", off: true });
  await open(null);
  if (!at) return;
  const box = dialog("Share a folder", "Nobody but you sees it until you give it to them.",
    h(".col.gap10", {}, way, list), field("Name people see", name),
    h(".ft", {}, button("Cancel", () => box.close()), press));
};

// ---- pages ----

const head = (title, sub, ...end) => h(".hd", {}, h("div", {}, h("h1.h1", {}, title), sub && h("p.sub", {}, sub)), h(".row.wrap", {}, ...end));
const table = (heads, rows) => h("section.p", {}, h(".tw", {}, h("table.tb.tall", {}, h("thead", {}, h("tr", {}, heads.map((x) => h("th", { scope: "col" }, x)))), h("tbody", {}, rows))));
const nameOf = (person, sub) => h("button.nm", { type: "button", onclick: () => show({ page: "person", id: person.id }) }, h("span.av", {}, [...person.name][0]), h("span", {}, h("b", {}, person.name), h("small", {}, sub)));

const STATES = { running: null, waiting: ["f2", "timer", "Waiting"], tonight: ["f2", "timer", "Tonight"], paused: ["f2", "pause", "Paused"], stuck: ["warn", "warn", "Stopped"], done: ["good", "check", "Ready"] };
const downloads = () => {
  // Torrents are Transmission's. They stand in the same list.
  const all = [...state.downloads, ...state.torrents];
  const is = (...names) => all.filter((d) => names.includes(d.state));
  const running = is("running", "waiting", "tonight", "paused", "stuck");
  const tabs = [[null, "All", all], ["running", "Running", is("running")], ["waiting", "Waiting", is("waiting", "tonight", "paused", "stuck")], ["done", "Finished", is("done")]];
  const shown = (tabs.find(([name]) => name === (place.show ?? null)) ?? tabs[0])[2];
  const add = button("Add a link", addLinks, { kind: "pri", icon: "plus", off: !state.folders.length && !state.transmission });
  if (!all.length) {
    return [head("Downloads", "Saved on this server."), h("section.p.empty", {}, icon("down", 28), h("h2.h2", {}, "No downloads yet"), h("p.f2", {}, state.torrentsMissing ?? (state.folders.length || state.transmission ? "Files land on this server, so your own computer can be off." : "Share a folder first. Files go there.")), state.folders.length || state.transmission ? add : button("Folders", () => show({ page: "folders" })))];
  }
  const pause = (d, on) => order(d.torrent ? { what: "pause-torrent", torrent: d.torrent, on } : { what: "pause", number: d.number, on });
  const row = (d) => {
    const part = d.size ? Math.min(100, Math.floor((d.done / d.size) * 100)) : 0;
    const bar = h("progress", { max: 100, value: part, "aria-label": `${part}% done` });
    const looks = STATES[d.state];
    const says = looks ? status(...looks) : h("span", {}, h("span.b", {}, size(d.speed)), h("span.f3.xs", {}, " a second"));
    const press = (name, words, act) => h("button.btn.ic.q.sm", { type: "button", "aria-label": `${words} ${d.name}`, title: words, onclick: act }, icon(name));
    const going = d.state !== "done" && (d.state === "paused" || d.state === "stuck" ? press("play", "Go on with", () => pause(d, false)) : press("pause", "Pause", () => pause(d, true)));
    const forget = () => (d.torrent ? sure(`Take ${d.name} off the list?`, "Transmission stops with it. Its files stay.", "Take off", () => order({ what: "forget-torrent", torrent: d.torrent })) : d.state === "done" ? order({ what: "forget", number: d.number }) : sure(`Stop ${d.name}?`, "What is here of it is deleted.", "Stop and delete", () => order({ what: "forget", number: d.number })));
    return h("tr", {}, h("th", { scope: "row" }, h("span.nm", {}, icon("file", 18), h("span.words", {}, h("b", {}, d.name || d.link), h("small", {}, d.trouble ?? (d.size ? size(d.size) : "Size not known"))))), h("td", {}, h(".row", {}, bar, h("span.sm.f2.part", {}, `${part}%`))), h("td.f2.words", {}, d.goes), h("td", {}, says), h("td.r", {}, h("span.row.ends", {}, going, press("close", "Take off the list:", forget))));
  };
  const ours = running.filter((d) => !d.torrent);
  const paused = ours.length > 0 && ours.every((d) => d.state === "paused");
  return [
    head("Downloads", state.speed ? `${size(state.speed)} a second, straight to the disk of this server.` : "Saved on this server.", ours.length > 0 && button(paused ? "Go on with all" : "Pause all", () => order({ what: "pause-all", on: !paused }), { icon: paused ? "play" : "pause" }), add),
    choice("Show", tabs.map(([name, words, list]) => [name, `${words}, ${list.length}`]), place.show ?? null, (name) => { place.show = name; draw(); }),
    state.torrentsMissing && h("p.sm.warn", {}, state.torrentsMissing),
    table(["Name", "Progress", "Goes to", "Speed", ""], shown.map(row)),
  ];
};

const addLinks = () => {
  const links = h("textarea.fld.links", { rows: 3, placeholder: "https://", spellcheck: "false", "aria-label": "Links" });
  const folder = h("select", { "aria-label": "Goes to" }, state.folders.map((f) => h("option", { value: f.id, selected: f.id === place.folder }, f.name)));
  const inside = h("input", { type: "text", placeholder: "Films/2026", spellcheck: "false", value: place.inside });
  let tonight = false;
  const when = h("div");
  const drawWhen = () => when.replaceChildren(choice("Start", [[false, "Now"], [true, "Tonight"]], tonight, (x) => { tonight = x; drawWhen(); }));
  drawWhen();
  const add = async (e) => {
    const press = e.currentTarget;
    press.disabled = true;
    const done = await order({ what: "download", links: links.value, folder: Number(folder.value), inside: inside.value.trim(), tonight });
    press.disabled = false;
    if (!done) return;
    Object.assign(place, { folder: Number(folder.value), inside: inside.value.trim() });
    box.close();
  };
  const box = dialog("Add a link", `Several go too, one on each line.${state.transmission ? " Magnet links go to Transmission, into its own folder." : ""}${state.folders.length ? "" : " For other links, share a folder first."}`,
    h("label.col.gap6", {}, h("span.sm.f2", {}, "Link"), links),
    state.folders.length > 0 && h(".half", {}, field("Goes to", [folder, icon("open")]), field("Folder in there", inside, "Optional. It has to be there already.")),
    state.folders.length > 0 && h(".col.gap6", {}, h("span.sm.f2", {}, "Start"), when, h("span.xs.f3", {}, "Tonight is from 2 to 7.")),
    h(".ft", {}, button("Cancel", () => box.close()), button("Download", add, { kind: "pri" })));
  links.focus();
};

const people = () => {
  const with_ = (p) => [p.devices.length > 0 && "ZDM", p.password && state.passwords && "FileZilla", p.invited && "Invited"].filter(Boolean).join(", ") || "Nothing yet";
  const rows = state.people.map((p) => h("tr", {}, h("th", { scope: "row" }, nameOf(p, p.owner ? "Owner" : p.login)), h("td.f2", {}, with_(p)), h("td.f2.words", {}, sees(p)), h("td", {}, p.over ? status("warn", "timer", "Their time is over") : connected(p).length ? status("good", "check", "Here now") : h("span.f3", {}, "Not here"))));
  const card = (name, title, words) => h("section.p", {}, h(".row", {}, h("span.ico", {}, icon(name)), h("p.b", {}, title)), h("p.sm.f2", {}, words));
  return [
    head("People", "Who may connect, and to what.", button("Add someone", addPerson, { kind: "pri", icon: "plus" })),
    table(["Name", "Connects with", "Sees", "Here"], rows),
    h(".g3", {}, card("user", "No online account", "You make people here, on your own server. Nobody signs up anywhere."), card("shield", "Each sees only their folders", "Two people connected at the same time see two different lists."), card("timer", "Taken back in a second", "Remove someone and they are out at once, on every device.")),
  ];
};

const person = () => {
  const p = state.people.find((x) => x.id === place.id);
  if (!p) return (place = { page: "people" }), people();
  const here = connected(p);
  const limit = (change) => order({ what: "limit", person: p.id, keepsAll: p.keepsAll, until: p.until, ...change });
  const day = p.until ? new Date(p.until * 1000) : null;
  // The input wants the day as it is here, not in Greenwich.
  const shown = day && new Date(day.getTime() - day.getTimezoneOffset() * 60000 - 1000).toISOString().slice(0, 10);
  const until = h("input.fld.date", { type: "date", "aria-label": "Until", value: shown, onchange: (e) => { const at = e.target.value && new Date(`${e.target.value}T00:00`); limit({ until: at ? Math.floor(at.setDate(at.getDate() + 1) / 1000) : null }); } });
  const mine = state.folders.filter((f) => rightOf(p, f)), hidden = state.folders.filter((f) => !rightOf(p, f));
  const remove = () => sure(`Remove ${p.name}?`, "They are out at once, on every device. Their files stay.", `Remove ${p.name}`, async () => { if (await order({ what: "remove-person", person: p.id })) show({ page: "people" }); });
  const rights = state.folders.map((f) => line("folder", f.name, null, choice(f.name, RIGHTS, rightOf(p, f), (right) => order({ what: "allow", person: p.id, folder: f.id, right }), p.owner)));
  return [
    h("span.crumb", {}, h("button", { type: "button", onclick: () => show({ page: "people" }) }, "People"), icon("right", 13), h("b", {}, p.name)),
    head(p.name, here.length ? `Connected from ${and(here.map((c) => c.from))}.` : p.over ? "Their time is over." : "Not connected.", button("New invitation", () => invite(p), { icon: "plus" }), !p.owner && button(`Remove ${p.name}`, remove, { kind: "dan", icon: "trash" })),
    h(".person", {},
      h(".col.gap16", {},
        titled(`What ${p.name} may do`, h("div", {}, rights.length ? rights : h("p.f3", {}, "No folder is shared yet."), !p.owner && line("shield", "Only add", "Can’t delete, replace or rename, also where they may write", toggle("Only add", p.keepsAll, (keepsAll) => limit({ keepsAll }))))),
        titled(`How ${p.name} connects`, h("div", {}, line("lock", "ZDM", p.devices.length ? "With the keys of their computers, no password" : p.invited ? "Invited, not used yet" : "Make an invitation to set up a computer"), line("key", "FileZilla and other SFTP programs", p.password ? `Name ${p.login} and a password, port ${state.sftpPort}` : "No password", button(p.password ? "New password" : "Make a password", () => givePassword(p), { kind: "sm" }), p.password && button("Take it away", () => order({ what: "password", person: p.id, on: false }), { kind: "sm" })), !p.owner && line("timer", "Until", "The last day they may come. Empty is no end", until)))),
      h(".col.gap16", {},
        titled(`What ${p.name} sees`, h("p.sm.f3", {}, `The list ${p.name} gets on this server.`), h(".win", {}, mine.length ? mine.map((f) => h(".li", {}, icon("folder", 16), h(".x", {}, h("p", {}, f.name)), h("span.xs.f3", {}, rightOf(p, f) === "read" ? "Read" : "Read and write"))) : h(".li", {}, h("span.f3", {}, "Nothing"))), hidden.length > 0 && h("p.sm.f3", {}, `${and(hidden.map((f) => f.name))} ${hidden.length === 1 ? "doesn’t" : "don’t"} appear at all.`)),
        titled("Devices", h("div", {}, p.devices.length ? p.devices.map((d) => line("server", d.name, d.finger, button("Remove", () => sure(`Remove ${d.name}?`, "It is out at once. A new invitation brings it back.", "Remove", () => order({ what: "remove-device", person: p.id, key: d.key })), { kind: "sm" }))) : h("p.f3", {}, "None yet."))))),
  ];
};

const folders = () => {
  const who = (f) => h(".row.wrap", {}, state.people.filter((p) => rightOf(p, f)).map((p) => h("span.av", { title: p.name }, [...p.name][0])));
  const remove = (f) => sure(`Stop sharing ${f.name}?`, "Nobody sees it any more. The files stay where they are.", "Stop sharing", () => order({ what: "remove-folder", folder: f.id }));
  const rows = state.folders.map((f) => h("tr", {}, h("th.words", { scope: "row" }, f.name), h("td.mono.sm.words", {}, f.path), h("td", {}, f.all ? h("span.f2", {}, `${size(f.free)} free of ${size(f.all)}`) : status("bad", "warn", "Can’t be opened now")), h("td", {}, who(f)), h("td.r", {}, h("button.btn.ic.q.sm", { type: "button", "aria-label": `Stop sharing ${f.name}`, onclick: () => remove(f) }, icon("trash")))));
  const share = button("Share a folder", shareFolder, { kind: "pri", icon: "plus" });
  if (!rows.length) return [head("Folders", "What this server shares."), h("section.p.empty", {}, icon("folder", 28), h("h2.h2", {}, "No folder yet"), h("p.f2", {}, "Choose a folder on this server. Then give it to people."), share)];
  return [head("Folders", "What this server shares. A folder nobody was given stays invisible to them.", share), table(["Name", "On the server", "Room", "Who sees it", ""], rows), h("p.sm.f3", {}, "What people delete or replace stays in a hidden bin in the folder for 30 days.")];
};

const logPage = () => {
  const wrong = (l) => l.what.startsWith("wrong");
  const shown = place.wrong ? log.filter(wrong) : log;
  const tabs = choice("Show", [[false, "Everything"], [true, `Problems, ${log.filter(wrong).length}`]], !!place.wrong, (wrong) => { place = { page: "log", wrong }; draw(); });
  const rows = shown.map((l) => h("tr", {}, h("td.f2", {}, time(l.at)), h("th.words", { scope: "row" }, l.who || "Unknown"), h(`td.words${wrong(l) ? ".warn" : ""}`, {}, `${l.what} ${l.path ?? ""}`), h("td.mono.sm.f3", {}, l.from ?? "")));
  return [head("Log", "Who did what on this server. Nobody can change it from outside.", tabs), rows.length ? table(["Time", "Who", "What happened", "From"], rows) : h("section.p.empty", {}, h("p.f2", {}, "Nothing yet."))];
};

const jellyfinForm = () => {
  const address = h("input", { type: "text", placeholder: "http://192.168.1.5:8096", spellcheck: "false", value: place.jellyfin, oninput: (e) => { place.jellyfin = e.target.value; } });
  const key = h("input", { type: "password", autocomplete: "off", spellcheck: "false" });
  const connect = async (e) => {
    e.currentTarget.disabled = true;
    if (await order({ what: "jellyfin", address: address.value, key: key.value })) say("Jellyfin is connected.");
  };
  return h("div", {}, h(".half", {}, field("Address", address), field("Key", key, "In Jellyfin: Dashboard, API Keys.")), h(".ft", {}, button("Connect", connect, { kind: "pri" })));
};

const transmissionForm = () => {
  const keep = (what, set) => h("input", { type: "text", autocomplete: "off", spellcheck: "false", value: place[what], oninput: (e) => { place[what] = e.target.value; }, ...set });
  const address = keep("transmission", { placeholder: "http://192.168.1.5:9091" });
  const login = keep("transmissionLogin");
  const password = h("input", { type: "password", autocomplete: "off", spellcheck: "false" });
  const connect = async (e) => {
    e.currentTarget.disabled = true;
    if (await order({ what: "transmission", address: address.value, login: login.value, password: password.value })) say("Transmission is connected.");
  };
  return h("div", {}, h(".half", {}, field("Address", address), field("Name", login, "Empty if it asks for none."), field("Password", password)), h(".ft", {}, button("Connect", connect, { kind: "pri" })));
};

const settings = () => {
  // What somebody is writing stays when the page is drawn again.
  const text = (what, set) => h("input", { type: "text", spellcheck: "false", value: place[what] ?? state[what], oninput: (e) => { place[what] = e.target.value; }, ...set });
  const name = text("name", { maxlength: 100 });
  const address = text("address", { placeholder: location.hostname });
  const save = async () => {
    if (await order({ what: "server", name: name.value.trim(), address: address.value.trim() })) say("Saved.");
  };
  return [
    head("Settings", "Few on purpose."),
    titled("This server", h(".half", {}, field("Name", name, "What the page is called."), field("Address", address, "How people reach it, for invitations. Best a name that works from outside too.")), h(".ft", {}, button("Save", save, { kind: "pri" }))),
    titled("Downloads", h("div", {},
      line("timer", "Speed limit", "So films keep playing. In MB a second, empty is none.", h("span.fld.short", {}, h("input", { type: "number", min: 0, step: "any", "aria-label": "Speed limit", value: state.limit ? state.limit / 1e6 : "", onchange: (e) => order({ what: "limits", down: Math.round(Math.max(0, Number(e.target.value)) * 1e6), atOnce: state.atOnce }) }))),
      line("down", "At the same time", "The others wait.", h("span.fld.short", {}, h("input", { type: "number", min: 1, max: 20, "aria-label": "At the same time", value: state.atOnce, onchange: (e) => order({ what: "limits", down: state.limit, atOnce: Math.min(20, Math.max(1, Math.round(Number(e.target.value)) || 1)) }) }))))),
    titled("Jellyfin", h("p.sm.f2", {}, "ZDM Server tells it when a download is ready, so that new films appear by themselves."),
      state.jellyfin
        ? line("check", state.jellyfin, "Told after each download", button("Take it away", () => order({ what: "jellyfin", address: "", key: "" }), { kind: "sm" }))
        : jellyfinForm()),
    titled("Transmission", h("p.sm.f2", {}, "It loads torrents. ZDM Server hands it magnet links and shows how far it is."),
      state.transmission
        ? line(state.torrentsMissing ? "warn" : "check", state.transmission, state.torrentsMissing ?? "Gets magnet links", button("Take it away", () => order({ what: "transmission", address: "", login: "", password: "" }), { kind: "sm" }))
        : transmissionForm()),
    titled("Connections", h("div", {},
      line("lock", "ZDM", `Port ${state.port}, encrypted. With the key of each computer.`, status("good", "check", "On")),
      line("key", "FileZilla and SFTP", `Port ${state.sftpPort}, encrypted. With name and password. No plain FTP.`, toggle("FileZilla and SFTP", state.passwords, (on) => order({ what: "passwords", on }))),
      line("shield", "Block after wrong passwords", "5 tries, then this address waits an hour.", status("good", "check", "On")))),
    titled("The key of this server", h("p.sm.f2", {}, "Programs show it when they connect the first time. It has to be the same."), h(".code", {}, h("span.words", {}, state.fingerprint), copy(state.fingerprint))),
    titled("This page", line("lock", "Lock it in this browser", "The next time it asks for the key again. A new key: sudo zdm-server new-key, then start the server again.", button("Lock", () => { store.removeItem(KEY); location.reload(); }, { kind: "sm" }))),
    h("p.xs.f3", {}, `ZDM Server ${state.version}`),
  ];
};

const PAGES = { downloads: [downloads, "Downloads", "down"], people: [people, "People", "user"], folders: [folders, "Folders", "folder"], log: [logPage, "Log", "list"], settings: [settings, "Settings", "gear"], person: [person] };

let shown = null;
/** Only the page is changed. A dialog that is taken out and put back is no longer one. */
const put = (page) => {
  if (shown) shown.replaceWith(page);
  else document.body.prepend(page);
  shown = page;
};

const draw = () => {
  if (!state.people.length) return first();
  document.title = state.name || "ZDM Server";
  const nav = (page) => h(`button.nav${place.page === page || (page === "people" && place.page === "person") ? ".on" : ""}`, { type: "button", "aria-current": place.page === page ? "page" : null, onclick: () => show({ page }) }, icon(PAGES[page][2], 16), PAGES[page][1]);
  const count = state.here.length;
  const side = h("nav.side", { "aria-label": "Main" },
    h(".row.brand", {}, h("img", { src: "logo.svg", alt: "" }), h("div", {}, h("p.b.words", {}, state.name || "ZDM Server"), h("p.xs.f3", {}, "ZDM Server"))),
    nav("downloads"), nav("folders"), nav("people"), nav("log"), h("span.sp"), nav("settings"),
    h(".card-gpu", {}, state.speed > 0 && h("span.row", {}, icon("down", 13), h("b", {}, size(state.speed)), h("span.f3.xs", {}, "a second")), h("span.f3.xs", {}, count === 1 ? "1 connection" : `${count} connections`)));
  put(h(".body", {}, side, h("main.main", {}, PAGES[place.page][0]())));
};

/** The first person is the owner. */
const first = () => {
  const name = h("input", { type: "text", maxlength: 100, autocomplete: "off" });
  const begin = async () => {
    const done = await order({ what: "add-person", name: name.value.trim(), login: loginOf(name.value) || "owner", rights: [] });
    if (done) show({ page: "folders" });
  };
  put(h(".ov", {}, h(".dlg", {}, h("h1.h2", {}, "Welcome to ZDM Server"), h("p.f2", {}, "You are its owner: you see everything, and make the others."), field("Your name", name), h(".ft", {}, button("Begin", begin, { kind: "pri" })))));
  name.focus();
};

const locked = () => {
  const words = "sudo zdm-server page";
  const input = h("input", { type: "password", autocomplete: "off", spellcheck: "false" });
  const open = (e) => {
    e.preventDefault();
    // Also when somebody pastes the whole address.
    store.setItem(KEY, input.value.trim().split("#").at(-1).split(" ").at(-1));
    show();
  };
  const tried = key();
  // One that is wrong, or was changed, isn't kept.
  store.removeItem(KEY);
  const wrong = tried && h("p.sm.warn", { role: "alert" }, "The key isn’t right.");
  put(h(".ov", {}, h("form.dlg", { onsubmit: open }, h("h1.h2", {}, "This page is locked"), h("p.f2", {}, "On the server, run this. It shows the key:"), h(".code", {}, h("span", {}, words), copy(words)), field("Key", input, store === localStorage ? "This browser remembers it until you lock the page." : "It is forgotten with this tab."), wrong, h(".ft", {}, h("button.btn.pri", {}, "Open")))));
  input.focus();
};

const theme = matchMedia("(prefers-color-scheme: light)");
const dress = () => { document.body.dataset.theme = theme.matches ? "light" : "dark"; };
theme.addEventListener("change", dress);
dress();
// Fresh while somebody looks, but not while they write or choose.
setInterval(() => {
  const busy = document.hidden || document.querySelector("dialog") || document.activeElement?.matches("input, select, textarea");
  if (state?.people.length && !busy) load().then(draw, (why) => why instanceof NoKey && stop());
}, 2000);
show();
