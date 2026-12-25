// Each action appears once, including optional commands without default keys.
const groups = {
  "Next six": {
    repeat: "Cycle repeat off, all and one during in-app playback. Also on the playbar when space permits.",
    shuffle: "Shuffle upcoming songs or restore their order. Also on the playbar when space permits.",
    jump: "Find the playing queue entry, even with duplicates. Opening Queue can leave a different row highlighted.",
    remove: "The Remove button appears on other queue entries when space allows. This key also removes the playing entry.",
    move_up: "Move a queue entry earlier without starting it. You can also drag between visible rows.",
    move_down: "Move a queue entry later without starting it. You can also drag between visible rows.",
  },
  "Navigation": {
    up: "Move through lists and choices. The arrow still works while typing in a filter.",
    down: "Move through lists and choices. Down also reaches Submit in the public comment editor.",
    prev_focus: "Step left. Shift+Tab also switches playlist sources while typing.",
    focus: "Step right. Tab also switches playlist sources while typing.",
    first: "Jump to the beginning of a long list or Help.",
    last: "Jump to the end of a long list or Help.",
    page_up: "Move a screen at a time in Help and offline lists. Signed-in music lists ignore this key.",
    page_down: "Move a screen at a time in Help and offline lists. Signed-in music lists ignore this key.",
    open: "Open the highlighted item, play a song or confirm the current choice.",
    cancel: "Back out of a view, dismiss an editor or cancel a pending sequence.",
    erase: "Standard text editing. Help shows this action when remapped.",
  },
  "Search & lists": {
    sort: "Toggle title sorting.",
    music_search: "Search the music service from any pane. Also available in the header and Browse.",
    filter: "Narrow the current list, find a playlist or search Help. Works without a catalog request.",
    previous_category: "Previous search category or Info tab, depending on focus.",
    next_category: "Next search category or Info tab, depending on focus.",
    add_to_playlist: "Open the playlist picker for the playing song, or the selection when idle. Tab switches sources when they differ.",
    share: "Copy the playing song’s YouTube Music link to the clipboard.",
  },
  "Playback": {
    pause: "Pause or resume the current song. Enter may start a different highlighted track.",
    previous: "Go to the previous song without moving focus.",
    next: "Skip to the next song without moving focus.",
    rewind: "Seek back five seconds. The progress bar supports larger jumps with the mouse.",
    seek: "Seek forward five seconds. The progress bar supports larger jumps with the mouse.",
    quieter: "Lower the volume one step. The wheel also works over the meter.",
    louder: "Raise the volume one step. The wheel also works over the meter.",
    mute: "Silence audio and restore the previous volume in one step.",
    meter: "Cycle the audio meter during in-app playback.",
    vibes_mode: "Toggle Vibes Mode. Unbound by default.",
  },
  "Queue": {
    queue: "Open Queue or return to the previous pane. Reopening can preserve the highlighted entry.",
    play_next: "Insert after the playing song, or move an existing queue entry there.",
    append: "Add to the end. In Related, an already queued song can be located instead.",
    undo: "Reverse the last safe queue edit. The temporary footer button is easy to miss.",
  },
  "Lyrics & info": {
    local_lyrics: "Optional file import. Local playback also accepts --lyrics.",
    comments: "Opens the Comments tab. It is also clickable in Info.",
    write_comment: "Start a note or comment. The composer also has a visible button.",
  },
  "Browse mixes": {
    recommendations: "Open Top Picks from the Browse menu.",
    radio: "Start a mix from a selected song through Browse.",
    discovery: "Open Discovery from the Browse menu.",
  },
  "Application": {
    menu: "Open song actions, sorting and settings. Also available in the header.",
    help: "Open the searchable list of active bindings.",
    revoke: "Optional Google access management. Revoking access and quitting are separate actions.",
    quit: "Request a confirmed exit from any pane or editor.",
  },
  "Shortcuts removed": {
    range: "Assign a shortcut to mark a range of songs. You can also Shift-click a range or Ctrl-click individual songs.",
    theme: "Assign a shortcut for the preview. A config edit can select a theme directly.",
    transliteration: "Assign a shortcut to switch scripts when a local lyric sheet has an alternate version.",
    mark_scope: "Click the footer button to edit matching marks or all marked songs.",
    related: "Click Related or use Left and Right in Info.",
    follow: "Click Follow off in the wide Lyrics pane to resume following timed lyrics.",
    lyrics: "Click Lyrics or use Left and Right in Info.",
    artist: "Assign a shortcut to show song details when signed in or open the artist in the demo.",
    playlists: "Open Playlists in Browse or the header.",
    refresh: "Click the refresh button to reload the open playlist, mix, Browse section or collection.",
    reload: "Settings reload automatically when you save a valid change.",
    browse: "From the list, move left for Browse. Esc returns. The shortcut saves a step when crossing from Info.",
    context: "From the list, move right to reopen the last Info tab. Esc returns. The shortcut also jumps straight from Browse.",
    home: "When signed in, Playlists opens the same destination. Home still has a separate entry in Browse for the demo and local files.",
    library: "When signed in, Playlists opens the same destination. The demo has a separate Library entry in Browse.",
    add_selection: "The playlist picker already switches from the playing song to the selection with Tab. The list’s add button opens the selection directly.",
  },
};
const names = {
  music_search: "Search the catalog", artist: "Artist or song details",
  add_to_playlist: "Add playing song to playlist", add_selection: "Add selection to playlist",
  write_comment: "Write note or comment", jump: "Find playing entry in Queue",
  play_next: "Play next in queue", refresh: "Refresh open list or mix",
};
const all = Object.values(groups).flatMap(Object.keys);
const choices = ["Keep", "Unbind", "Remove"];
const storageKey = "vibes.control-review.v1";
const $ = selector => document.querySelector(selector);
const el = (tag, text) => {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
};
let preset = "left", group = "Next six", decisions = {};
try {
  const saved = JSON.parse(localStorage.getItem(storageKey));
  for (const id of all) {
    if (saved?.[id] === "Unbind" && !bindings[id][1].length) continue;
    if (choices.includes(saved?.[id])) decisions[id] = saved[id];
  }
} catch { /* Storage is optional for local files. */ }

function update() {
  const reviewed = all.filter(id => decisions[id]);
  $("#count").textContent = reviewed.length + " of " + all.length + " reviewed";
  $("#copy").disabled = !reviewed.length;
  $("#result").hidden = true;
  $("#status").textContent = "";
  document.querySelectorAll(".options button").forEach(button => {
    button.setAttribute("aria-pressed", decisions[button.parentElement.dataset.id] === button.textContent);
  });
  document.querySelectorAll("nav button").forEach(button => {
    button.setAttribute("aria-pressed", !$("#query").value.trim() && group === button.dataset.group);
  });
}

function decide(id, choice) {
  if (decisions[id] === choice) delete decisions[id];
  else decisions[id] = choice;
  update();
  try {
    localStorage.setItem(storageKey, JSON.stringify(decisions));
    $("#status").textContent = "Saved in this browser";
  } catch {
    $("#status").textContent = "Only saved until you close this page";
  }
}

function render() {
  const term = $("#query").value.trim().toLowerCase();
  const view = $("#view");
  view.replaceChildren();
  let total = 0;
  for (const [title, items] of Object.entries(groups)) {
    if (!term && group !== "All controls" && group !== title) continue;
    const list = el("ul");
    for (const [id, note] of Object.entries(items)) {
      const [label, left, vim = left] = bindings[id];
      const keys = (preset === "left" ? left : vim).map(k => /^[A-Z]$/.test(k) ? "Shift+" + k : k);
      const name = names[id] || label;
      const match = term.length === 1 ? keys.some(k => k.toLowerCase() === term) :
        [title, id, name, ...keys, keys.length ? "" : "unbound"].some(value => value.toLowerCase().includes(term));
      if (term && !match) continue;
      const row = el("li");
      row.dataset.action = id;
      const heading = el("div", name);
      heading.className = "title";
      if (!keys.length) heading.append(el("small", "Unbound"));
      for (const key of keys) heading.append(el("kbd", key));
      const options = el("div");
      options.className = "options";
      options.dataset.id = id;
      options.setAttribute("role", "group");
      options.setAttribute("aria-label", name);
      for (const choice of choices) {
        const button = el("button", choice);
        button.disabled = choice === "Unbind" && !keys.length;
        button.onclick = () => decide(id, choice);
        options.append(button);
      }
      const reason = el("p", note);
      row.append(heading, options, reason);
      list.append(row);
      total++;
    }
    if (list.childElementCount) view.append(el("h2", title), list);
  }
  $("output").textContent = total + (total === 1 ? " action" : " actions");
  if (!total) view.append(el("p", "No matches"));
  update();
}

for (const name of [...Object.keys(groups), "All controls"]) {
  const button = el("button", name);
  button.dataset.group = name;
  button.append(el("small", String(name === "All controls" ? all.length : Object.keys(groups[name]).length)));
  button.onclick = () => {
    group = name;
    $("#query").value = "";
    render();
    window.scrollTo(0, 0);
  };
  $("nav").append(button);
}
for (const id of ["left", "vim"]) {
  $("#" + id).onclick = () => {
    preset = id;
    for (const button of document.querySelectorAll(".presets button")) button.setAttribute("aria-pressed", button.id === preset);
    render();
  };
}
$("#query").oninput = render;
document.onkeydown = event => {
  if (event.key === "/" && !event.ctrlKey && !event.metaKey && !event.altKey && event.target !== $("#query")) {
    event.preventDefault();
    $("#query").focus();
  }
};
$("#copy").onclick = async () => {
  const text = choices.map(choice => {
    const ids = all.filter(id => decisions[id] === choice);
    return ids.length ? choice + " — " + ids.join(", ") : "";
  }).filter(Boolean).join("\n");
  try {
    await navigator.clipboard.writeText(text);
    $("#status").textContent = "Copied for review";
  } catch {
    const result = $("#result");
    result.value = text;
    result.hidden = false;
    result.focus();
    result.select();
    $("#status").textContent = "Select and copy the text below";
  }
};
render();
