const groups = {
  Queue: "queue play_next append jump move_up move_down remove undo shuffle repeat",
  Playback: "pause previous next rewind seek quieter louder mute meter vibes_mode",
  Navigation: "up down first last page_up page_down prev_focus focus browse context open cancel",
  "Search & browse": "music_search filter previous_category next_category home library playlists refresh recommendations radio discovery",
  "Tracks & playlists": "add_to_playlist add_selection share range mark_scope artist sort",
  "Lyrics & info": "lyrics follow transliteration local_lyrics related comments write_comment",
  Application: "help menu theme reload erase revoke quit",
};

const labels = {
  open: "Play, open or confirm",
  music_search: "Search YouTube Music",
  artist: "Show artist or details",
  add_to_playlist: "Add playing song to playlist",
  add_selection: "Add selection to playlist",
  range: "Start or finish range",
  mark_scope: "All marks or matches only",
  follow: "Follow timed lyrics",
  transliteration: "Toggle transliteration",
  write_comment: "Write note or comment",
  play_next: "Play next in queue",
  jump: "Find playing song in queue",
  refresh: "Refresh open list or mix",
};

const tasks = Object.entries(groups).flatMap(([group, ids]) =>
  ids.split(" ").map(id => {
    const [label, left, vim = left] = bindings[id];
    return { id, group, label: labels[id] || label, left, vim };
  })
);

const view = document.querySelector("#view");
const query = document.querySelector("#query");
const reset = document.querySelector("#reset");
let preset = "left";
let pane = "Tracks";
let layer = "All";
let key = "";

function normalize(chord) {
  if (/^[A-Z]$/.test(chord)) return "Shift+" + chord;
  return chord.replace(/\b[a-z]\b/g, c => c.toUpperCase());
}

function matches(item, term) {
  if (!term) return true;
  if (term === "unbound") return !item.keys.length;
  const keys = item.keys.map(k => k.toLowerCase());
  if (term.length === 1) return keys.some(k => k === term || k.endsWith("+" + term) || k.split(" ").includes(term));
  if (/^g [a-z]$/.test(term)) return keys.includes(term);
  return [item.group, item.label, item.id, ...keys].some(s => s.toLowerCase().includes(term))
    || keys.some(k => k.replace("+", " ") === term);
}

function keycaps(keys) {
  if (!keys.length) return '<span class="unbound">Unbound</span>';
  // The Vim preset includes literal less-than and greater-than keys.
  return keys.map(k => k.split(" ").map(part =>
    '<kbd>' + part.replace("<", "&lt;").replace(">", "&gt;") + '</kbd>'
  ).join(' <small>then</small> ')).join(' <small>or</small> ');
}

function list(items) {
  return '<ul>' + items.map(item =>
    `<li data-action="${item.id}"><span class="action">${item.label}</span><span class="keys">${keycaps(item.keys)}</span></li>`
  ).join("") + '</ul>';
}

function section(name, items) {
  return items.length ? `<section><h2>${name}</h2>${list(items)}</section>` : "";
}

function columns(layout, items) {
  const content = layout.map(column => column.map(group =>
    section(group, items.filter(item => item.group === group))
  ).join("")).filter(Boolean);
  return content.map(html => `<div class="stack">${html}</div>`).join("");
}

function byTask(items) {
  const layout = [["Queue", "Playback"], ["Navigation", "Search & browse"],
    ["Tracks & playlists", "Lyrics & info", "Application"]];
  view.innerHTML = '<div class="columns">' + columns(layout, items) + '</div>';
  return items;
}

// A pane is a reading order for Help. Shared actions appear wherever useful.
const panes = {
  Browse: {
    title: "Browse",
    sample: "Home · Mixes",
    note: "Search opens YouTube Music when signed in. Filter narrows the focused list.",
    ids: "browse open filter music_search previous_category next_category refresh home library playlists recommendations radio discovery",
  },
  Tracks: {
    title: "Tracks",
    sample: "Night Lines",
    note: "Ctrl+A opens the playlist picker. Tab switches between the playing song and the list selection when they differ.",
    ids: "open filter sort artist range mark_scope add_to_playlist add_selection queue play_next append undo",
  },
  Info: {
    title: "Info",
    sample: "Lyrics · Related",
    note: "Enter on a timed lyric seeks to that line. In Related it adds the song to the queue during in-app playback.",
    ids: "context lyrics follow transliteration local_lyrics related comments write_comment open queue append",
  },
  Queue: {
    title: "Queue",
    sample: "Up next",
    note: "Play next moves the highlighted entry just after the playing song. Remove affects only the queue.",
    ids: "queue play_next append jump open move_up move_down remove undo shuffle repeat",
  },
  Playbar: {
    title: "Playbar",
    sample: "Window Seat  /  North Ferry",
    note: "These playback controls are available while browsing. The external player controls depend on browser support.",
    ids: "pause previous next rewind seek quieter louder mute add_to_playlist share jump",
  },
  General: {
    title: "General",
    sample: "Help · Settings",
    note: "In a text field, printable keys insert text. Use Esc to return to the previous screen.",
    ids: "help menu cancel erase theme reload revoke quit",
  },
};

function choice(attr, value, selected, html, disabled = false) {
  return `<button data-${attr}="${value}" aria-pressed="${selected}" ${disabled ? "disabled" : ""}>${html}</button>`;
}

function byPane(items) {
  const layout = Object.entries(panes).map(([id, p]) =>
    choice("pane", id, pane === id, `<strong>${p.title}</strong><span>${p.sample}</span>`)
  ).join("");
  const here = panes[pane];
  const find = ids => ids.split(" ").map(id => items.find(i => i.id === id)).filter(Boolean);
  const local = find(here.ids);
  const shared = find(groups.Navigation).filter(item => !local.includes(item));
  const other = query.value.trim() ? items.filter(i => !local.includes(i) && !shared.includes(i)) : [];
  view.innerHTML = `<div class="panes" role="group" aria-label="Player area">${layout}</div>
    <p class="note">${here.note}</p>
    <div class="columns context">
      ${section(here.title, local)}
      ${section("Shared navigation", shared)}
      ${section("Other areas", other)}
    </div>`;
  return [...local, ...shared, ...other];
}

const layers = ["All", "Plain", "Shift", "Ctrl", "Alt", "G then", "Unbound"];
function modifier(k) {
  if (!k) return "Unbound";
  if (k.includes(" ")) return "G then";
  return k.length > 1 && k.includes("+") ? k.split("+")[0] : "Plain";
}

function base(k) {
  return k === "+" ? k : k.split(/[+ ]/).at(-1);
}

function byKey(items, term) {
  // Index every alias so a Vim binding can occur under two different keys.
  const entries = items.flatMap(item => (item.keys.length ? item.keys : [""]).map(k =>
    ({ ...item, keys: k ? [k] : [], layer: modifier(k), base: base(k) })
  )).filter(entry => matches(entry, term)).sort((a,b) => a.base.localeCompare(b.base, "en"));
  const active = entries.filter(e => layer === "All" || layer === e.layer);
  const uses = (entry, k) => entry.base === k || (k === "G" && entry.layer === "G then");
  const filtered = active.filter(e => !key || uses(e, key));
  const switches = layers.map(name => choice("layer", name, name === layer, name)).join("");
  const rows = [
    [..."QWERTYUIOP"], [..."ASDFGHJKL"], [..."ZXCVBNM", "/", "?", "+", "-"],
    ["Tab", "Space", "Enter", "Esc", "Backspace", "Home", "End", "PageUp", "PageDown"],
    ["Left", "Up", "Down", "Right", ...(preset === "vim" ? ["<", ">"] : [])],
  ];
  const board = rows.map(row => '<div>' + row.map(k =>
    choice("key", k, key === k, k === "<" ? "&lt;" : k, !active.some(e => uses(e, k)))
  ).join("") + '</div>').join("");
  const layout = [["Plain", "G then"], ["Shift", "Alt", "Unbound"], ["Ctrl", "Special keys"]];
  const groups = columns(layout, filtered.map(entry => ({
    ...entry, group: entry.layer === "Plain" && entry.base.length > 1 ? "Special keys" : entry.layer
  })));
  view.innerHTML = `<div class="layers" role="group" aria-label="Modifier or sequence">${switches}</div>
    <div class="board" role="group" aria-label="Filter by key" ${layer === "Unbound" ? "hidden" : ""}>${board}</div>
    <div class="columns index">${groups}</div>`;
  return filtered;
}

function render() {
  const active = document.activeElement;
  const current = view.contains(active) ? [...active.attributes].find(a => a.name.startsWith("data-")) : null;
  const mode = ["B","C"].includes(location.hash.slice(1)) ? location.hash.slice(1) : "A";
  document.querySelectorAll("nav a").forEach(link => {
    if (link.hash === "#" + mode) {
      link.setAttribute("aria-current", "page");
      document.title = link.textContent + " · Keybindings · vibes";
    } else link.removeAttribute("aria-current");
  });
  document.querySelectorAll(".presets button").forEach(btn => btn.setAttribute("aria-pressed", btn.id === preset));
  const term = query.value.trim().toLowerCase().replace("⇧", "shift+").replace("⌃", "ctrl+").replace("g then ", "g ");
  const items = tasks.map(t => ({...t, keys: t[preset].map(normalize)})).filter(item => matches(item, term));
  const visible = { A: byTask, B: byPane, C: byKey }[mode](items, term);
  const count = new Set(visible.map(t => t.id)).size;
  document.querySelector("output").textContent = count + (count === 1 ? " action" : " actions");
  if (!count) view.insertAdjacentHTML("beforeend", '<p class="empty">No matching actions. Clear the filters to start over.</p>');
  reset.hidden = !query.value && !(mode === "C" && (key || layer !== "All"));
  document.querySelector("#slash").hidden = !reset.hidden;
  if (current) {
    const button = [...view.querySelectorAll("button")].find(btn => btn.getAttribute(current.name) === current.value);
    button?.focus({ preventScroll: true });
  }
}

function clearFilters() {
  query.value = key = "";
  layer = "All";
  query.focus();
  render();
}

reset.onclick = clearFilters;
query.oninput = () => {
  layer = "All";
  key = "";
  render();
};
document.querySelector(".presets").onclick = event => {
  if (!event.target.id) return;
  preset = event.target.id;
  key = "";
  render();
};
view.onclick = event => {
  const button = event.target.closest("button");
  if (!button) return;
  const data = button.dataset;
  if (data.pane) pane = data.pane;
  if (data.layer) {
    layer = data.layer;
    key = "";
  }
  if (data.key) key = key === data.key ? "" : data.key;
  render();
};
document.addEventListener("keydown", event => {
  if (event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
  if (event.key === "/" && event.target !== query) {
    event.preventDefault();
    query.select();
  }
  if (event.key === "Escape" && !reset.hidden) {
    event.preventDefault();
    clearFilters();
  }
});
window.onhashchange = render;
render();
