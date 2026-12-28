import init, * as kff from "./pkg/kff_web.js";
import { FILTER, Serial } from "./serial.js";
import { unzip } from "./zip.js";

const $ = (id) => document.getElementById(id);
const LOG_LIMIT = 1 << 20;
// Gets the files of links, see relay/worker.js.
const RELAY = "https://kff-relay.shinynewthings.net/";
// The helper is downloaded from upstream, not shipped here. The pinned commit
// and hash make sure that the C64 only ever gets this exact file.
const HELPER_URL =
  "https://codeberg.org/api/v1/repos/KimJorgensen/KungFuFlash/raw/3rd_party/ef3utils/ef3usb.prg" +
  "?ref=c531db3779295cda2582294aabb6c3ff654b1e48";
const HELPER_SHA256 = "521370467c1b6dd31a6cf5845e93c15946eb3593135e8056d6d3f8b6cb2ad391";

let file = null; // { name, data }
let picture = null;
let disks = []; // the chosen disk images, as { name, data, changed }
// With no known length, a playlist moves on after this many seconds.
const SID_SECONDS = 180;
let sid = null; // { tunes, names, at, song }
let sidLengths = null; // the contents of Songlengths.md5
let sidStarted = null; // when the song that plays began
let sidPaused = null; // when SPACE on the C64 paused it
let acid = null;
// Which of our programs the C64 runs: "show", "sid" or "acid". "unknown" is
// something that only a reset ends; null may be the launcher.
let running = null;
let working = false;
let log = [];
let logSize = 0;

const serial = new Serial({
  onData: receive,
  onClose: () => {
    status("Disconnected");
    running = null;
    update();
  },
});

function status(text, isError = false) {
  $("status").textContent = text;
  $("status").classList.toggle("error", isError);
}

function update() {
  if (running === null) sidStarted = null;
  showTime();
  const connected = Boolean(serial.port);
  for (const el of document.querySelectorAll("[data-needs]")) {
    el.disabled = working || !connected || (el.dataset.needs === "file" && !file);
  }
  $("connect").textContent = connected ? "Disconnect" : "Connect";
  $("connect").disabled = working || !("serial" in navigator);
  $("cancel").hidden = !working;
}

// ---- monitor ----

function render(bytes) {
  switch ($("view").value) {
    case "hex":
      return Array.from(bytes, (b) => b.toString(16).padStart(2, "0") + " ").join("");
    case "petscii":
      return kff.petsciiToText(bytes);
    default:
      return new TextDecoder().decode(bytes);
  }
}

function append(text) {
  const out = $("output");
  const atEnd = out.scrollTop + out.clientHeight >= out.scrollHeight - 4;
  out.append(text);
  while (out.textContent.length > 100_000 && out.childNodes.length > 1) out.firstChild.remove();
  if (atEnd) out.scrollTop = out.scrollHeight;
}

function receive(bytes) {
  if (running === "sid") {
    // Keys on the C64, not text.
    const key = String.fromCharCode(bytes.at(-1));
    const command = { N: "n", P: "p", F: "f", B: "b" }[key];
    if (command) changeSong(command);
    if (key === "M") reset();
    if (key === "S") sidPaused ??= Date.now();
    if (key === " " && sidPaused !== null) {
      if (sidStarted !== null) sidStarted += Date.now() - sidPaused;
      sidPaused = null;
    }
    return;
  }
  if (!log.length) $("monitor").open = true;
  log.push(bytes);
  logSize += bytes.length;
  while (logSize > LOG_LIMIT && log.length > 1) logSize -= log.shift().length;
  append(render(bytes));
}

// ---- transfers ----

function onEvent(kind, text, done, total) {
  const bar = $("progress");
  if (kind === "progress") {
    bar.hidden = false;
    if (total) {
      bar.max = total;
      bar.value = done;
    } else {
      bar.removeAttribute("value");
      status(`${done} bytes received`);
    }
  } else {
    status(kind === "waiting" ? `Waiting: ${text}` : text);
  }
}

const reset = () => transfer("Reset", async () => {
  await serial.reset();
  running = null;
});

async function transfer(label, action) {
  if (working) return;
  working = true;
  sidStarted = null; // only play() of a SID file sets it again
  update();
  status(`${label}...`);
  serial.begin();
  let menu = false;
  try {
    await action();
    status(`${label}: done`);
  } catch (error) {
    menu = error.message === "back to the launcher"; // C= with DEL on the C64
    status(`${label}: ${error.message}`, !menu);
    // A cancelled write leaves the stream unusable.
    if (error.message.includes("cancelled")) {
      await serial.close();
      running = null;
    }
  } finally {
    serial.end();
    working = false;
    $("progress").hidden = true;
    update();
  }
  if (menu) await reset();
}

function download(name, bytes) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([bytes]));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10_000);
}

async function readFile(source) {
  return { name: source.name, data: new Uint8Array(await source.arrayBuffer()) };
}

async function downloadHelper() {
  const response = await fetch(HELPER_URL, { signal: AbortSignal.timeout(20_000) });
  if (!response.ok) throw new Error(`download failed (HTTP ${response.status})`);
  const data = new Uint8Array(await response.arrayBuffer());
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", data));
  const hex = Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join("");
  if (hex !== HELPER_SHA256) throw new Error("the downloaded helper is not the expected file");
  return data;
}

/** Calls `use` with a chosen file, then clears the picker so it can be reused. */
function onPick(id, use) {
  $(id).addEventListener("change", async (event) => {
    const chosen = event.target.files[0];
    event.target.value = "";
    if (chosen) await use(await readFile(chosen));
  });
}

const run = (entry) =>
  transfer(`Run ${entry ?? file.name}`, async () => {
    sidStarted = null;
    if (running) await serial.reset(); // back to the launcher
    running = "unknown";
    await kff.run(serial, file.name, file.data, entry, onEvent);
  });

// ---- pictures, SID files and the bass line ----

/** Calls `action(again)`. `again` says that the C64 runs `program` already. */
async function play(program, action, returns = true) {
  const again = running === program;
  sidStarted = null;
  if (running && !again) await serial.reset();
  running = "unknown"; // also if this fails
  await action(again);
  if (returns) running = program;
  sidPaused = null;
  if (program === "sid") sidStarted = Date.now();
}

function showTime() {
  const seconds = Math.floor(((sidPaused ?? Date.now()) - sidStarted) / 1000);
  const time = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  $("sid-time").textContent = sidStarted === null ? "" : time;
  if (sidStarted === null || working || !sid) return;
  const after = sid.tunes.after(sid.at, sid.song, SID_SECONDS);
  if (after && seconds >= after[0]) goTo(after[1], after[2]);
}

function convert() {
  picture?.free();
  picture = null;
  picture = new kff.Picture(file.data, $("mode").value);
  const pixels = picture.preview();
  $("preview").hidden = !pixels;
  $("no-preview").hidden = Boolean(pixels);
  if (pixels) {
    const image = new ImageData(new Uint8ClampedArray(pixels), 320, 200);
    $("preview").getContext("2d").putImageData(image, 0, 0);
  }
}

function showSong() {
  const { tunes, names, at, song } = sid;
  const [title, author, released] = tunes.text(at);
  $("sid-title").textContent = title || names[at];
  $("sid-author").textContent = [author, released].filter(Boolean).join(", ");
  const file = tunes.count > 1 ? `Tune ${at + 1} of ${tunes.count}, song` : "Song";
  $("sid-song").textContent = `${file} ${song} of ${tunes.songs(at)}`;
  for (const id of ["sid-previous-file", "sid-next-file"]) $(id).hidden = tunes.count < 2;
}

function playSong() {
  const { tunes, at, song } = sid;
  return transfer(`Song ${song} of ${tunes.songs(at)}`, () =>
    play("sid", (again) => tunes.play(serial, at, song, again, onEvent), tunes.returns(at)));
}

function goTo(at, song) {
  sid.at = at;
  sid.song = song;
  showSong();
  playSong();
}

/** `command` is one that `kff sid` takes: n, p, f or b. */
function changeSong(command) {
  if (working || !sid) return;
  const next = sid.tunes.choose(sid.at, sid.song, command);
  if (next) goTo(next[0], next[1]);
}

/** The SID files among `chosen`, in the order of a playlist if there is one. */
function inOrder(chosen) {
  const tunes = chosen.filter((f) => /\.sid$/i.test(f.name));
  const lists = chosen.filter((f) => /\.m3u8?$/i.test(f.name));
  if (!lists.length) return tunes.sort((a, b) => a.name.localeCompare(b.name));
  // The page cannot open paths, so the playlist names files that were chosen.
  return lists
    .flatMap((list) => new TextDecoder().decode(list.data).split("\n"))
    .map((line) => line.trim())
    .filter((line) => line && !line.startsWith("#"))
    .map((line) => line.split(/[/\\]/).pop().toLowerCase())
    .map((name) => tunes.find((f) => f.name.toLowerCase() === name))
    .filter(Boolean);
}

function openSids(chosen) {
  const tunes = new kff.Sids();
  const names = [];
  let problem = "";
  for (const { name, data } of inOrder(chosen)) {
    try {
      tunes.add(data);
      names.push(name);
    } catch (error) {
      problem = `${name}: ${error.message}`;
    }
  }
  if (!names.length) {
    tunes.free();
    throw new Error(problem || "choose the SID files together with their playlist");
  }
  sid?.tunes.free();
  sid = { tunes, names, at: 0, song: tunes.first(0) };
  applyLengths();
  showSong();
  $("sid").hidden = false;
  if (problem) status(problem, true);
}

function applyLengths() {
  if (!sid || !sidLengths) return;
  const found = sid.tunes.read_lengths(sidLengths);
  status(`Song lengths: ${found} of ${sid.tunes.count} files found`);
}

/** The file types that the page knows. */
const known = (name) => $("file").accept.split(",").some((type) => name.toLowerCase().endsWith(type));

/** The contents of ZIP files, in their place. */
async function unpack(files) {
  const out = [];
  for (const f of files) {
    if (!/\.zip$/i.test(f.name)) {
      out.push(f);
      continue;
    }
    const inside = await unzip(f.data, (name) => known(name) && !/\.zip$/i.test(name));
    if (!inside.length) throw new Error(`${f.name} has no file for the C64`);
    out.push(...inside);
  }
  return out;
}

/** A ZIP file with several things in it: pick one. */
function listZip(title, files) {
  file = null;
  $("file-name").textContent = title;
  const table = $("entries");
  table.replaceChildren();
  for (const f of files) {
    const row = table.insertRow();
    row.insertCell().textContent = f.name;
    const button = document.createElement("button");
    button.textContent = "Choose";
    button.addEventListener("click", () => show([f], f.name));
    row.insertCell().append(button);
  }
  $("run").hidden = $("disk").hidden = true;
  $("loaded").hidden = false;
}

/** Shows the part of the page for these files. */
async function choose(sources) {
  if (!$("disk-stop").hidden) {
    status("Stop the disk drive before you choose other files", true);
    return;
  }
  if (disks.some((d) => d.changed) && !confirm("Forget the changes to the disk?")) return;
  const chosen = await Promise.all(Array.from(sources, readFile));
  let all;
  try {
    all = await unpack(chosen);
  } catch (error) {
    status(error.message, true);
    return;
  }
  const zipped = chosen.find((f) => /\.zip$/i.test(f.name));
  show(all, zipped?.name);
}

/** As `choose`, for files that are read. `zip` is where they came from, if a ZIP. */
function show(all, zip) {
  const lengths = all.find((f) => /\.md5$/i.test(f.name));
  if (lengths) {
    sidLengths = lengths.data;
    applyLengths();
  }
  const rest = all.filter((f) => f !== lengths);
  if (!rest.length) return;
  const first = rest[0];
  const program = /\.(prg|p00|crt|d64|d71|d81|t64)$/i.test(first.name);
  const images = rest.filter((f) => isDisk(f.name));
  const tune = rest.some((f) => /\.(sid|m3u8?)$/i.test(f.name));
  if (working && !program) return; // it may be in use
  for (const id of ["loaded", "picture", "sid"]) $(id).hidden = true;
  file = null;
  sidStarted = null;
  try {
    if (tune) {
      openSids(rest);
    } else if (zip && rest.length > 1 && !rest.every((f) => isDisk(f.name))) {
      listZip(zip, rest);
    } else if (program) {
      openDisks(images);
      listProgram(images[0] ?? first);
    } else {
      file = first;
      convert();
      $("picture-name").textContent = first.name;
      $("convert").hidden = !isPhoto(first.data);
      $("picture").hidden = false;
    }
  } catch (error) {
    file = null;
    status(error.message, true);
  }
  update();
}

/** PNG or JPEG, which can become several things. */
const isPhoto = (data) => (data[0] === 0x89 && data[1] === 0x50) || (data[0] === 0xff && data[1] === 0xd8);

const NOTES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const STORAGE = "kff-patterns";
let shownAcid = "";

function openAcid() {
  try {
    acid = new kff.Acid(localStorage.getItem(STORAGE) ?? undefined, (text) =>
      localStorage.setItem(STORAGE, text));
  } catch (error) {
    // Saving must not destroy what is there.
    status(`Your saved patterns cannot be used: ${error.message}`, true);
    acid = new kff.Acid(undefined, () => {
      throw new Error("the saved patterns in this browser are damaged");
    });
  }

  for (let i = 0; i < 16; i++) {
    const step = document.createElement("div");
    const note = document.createElement("select");
    note.append(new Option("-", ""));
    for (let n = 12; n < 108; n++) note.append(new Option(NOTES[n % 12] + (Math.floor(n / 12) - 1), n));
    note.ariaLabel = `Note of step ${i + 1}`;
    const [accent, slide] = ["Accent", "Slide"].map((name) => {
      const box = document.createElement("input");
      box.type = "checkbox";
      box.ariaLabel = box.title = `${name}, step ${i + 1}`;
      return box;
    });
    step.append(i + 1, note, accent, slide);
    step.addEventListener("change", () => {
      const value = note.value === "" ? undefined : Number(note.value);
      acid.setStep(i, value, accent.checked, slide.checked);
      drawAcid();
    });
    $("acid-steps").append(step);
  }
  kff.Acid.knobs().forEach(([key, min, max], i) => {
    const label = document.createElement("label");
    const name = document.createElement("span");
    name.textContent = key;
    const range = document.createElement("input");
    Object.assign(range, { type: "range", min, max });
    range.addEventListener("input", () => {
      acid.set(i, Number(range.value));
      drawAcid();
    });
    label.append(name, range, document.createElement("output"));
    $("acid-knobs").append(label);
  });
  drawAcid();
}

function drawAcid() {
  const text = acid.state();
  if (text === shownAcid) return;
  shownAcid = text;
  const state = JSON.parse(text);
  const pattern = $("acid-pattern");
  if (pattern.length !== state.names.length) {
    pattern.replaceChildren(...state.names.map((name, i) => new Option(name, i)));
  }
  pattern.value = state.next ?? state.at;
  $("acid-state").textContent =
    state.next !== null ? "after this one" : state.changed ? "changed" : "";
  Array.from($("acid-steps").children).slice(1).forEach((el, i) => {
    el.hidden = i >= state.steps.length;
    el.classList.toggle("playing", state.playing === i);
    if (el.hidden) return;
    const [note, accent, slide] = el.children;
    const step = state.steps[i];
    note.value = step[0] ?? "";
    accent.checked = step[1];
    slide.checked = step[2];
  });
  Array.from($("acid-knobs").children).forEach((label, i) => {
    label.children[1].value = state.knobs[i];
    label.children[2].textContent = state.values[i].toLowerCase();
  });
}

async function startAcid() {
  const draw = () => {
    if ($("acid-stop").hidden) return;
    if (JSON.parse(acid.state()).playing !== null) $("progress").hidden = true;
    drawAcid();
    requestAnimationFrame(draw);
  };
  await transfer("Bass line", () =>
    play("acid", (again) => {
      $("acid-stop").hidden = false;
      draw();
      return acid.live(serial, again, onEvent);
    }));
  $("acid-stop").hidden = true;
  drawAcid();
}

function saveAcid() {
  const { names, builtIn, at, name } = JSON.parse(acid.state());
  const wanted = prompt("Name of the pattern, at most 16 letters and digits:", at < builtIn ? "" : name);
  if (wanted === null) return;
  const old = names.indexOf(wanted.trim().toUpperCase());
  if (old >= builtIn && !confirm(`Replace ${names[old]}?`)) return;
  try {
    acid.save(wanted);
    status(`Saved ${wanted.trim().toUpperCase()}`);
  } catch (error) {
    status(error.message, true);
  }
  drawAcid();
}

/** The folder for `kff.serve`, from a directory handle of the browser. */
const folder = (handle) => ({
  name: handle.name,
  async list() {
    const files = [];
    for await (const [name, file] of handle.entries()) {
      if (file.kind === "file" && /\.(prg|p\d\d)$/i.test(name)) files.push(file);
    }
    const sizes = files.map(async (f) => [f.name, (await f.getFile()).size]);
    return (await Promise.all(sizes)).flat();
  },
  async read(name) {
    const file = await (await handle.getFileHandle(name)).getFile();
    return new Uint8Array(await file.arrayBuffer());
  },
  async write(name, data) {
    const file = await handle.getFileHandle(name, { create: true });
    const out = await file.createWritable();
    await out.write(data);
    await out.close(); // only this changes the file
  },
});

async function startServe() {
  let handle;
  try {
    handle = await showDirectoryPicker({ mode: "readwrite" });
  } catch (error) {
    if (error.name !== "AbortError") status(error.message, true);
    return;
  }
  const stop = $("serve-stop");
  const device = Number($("serve-device").value);
  $("serve-device").disabled = true;
  await transfer(`Disk drive ${device}`, () =>
    play(`serve ${device}`, async (again) => {
      stop.hidden = false;
      const goesOn = () => {
        $("progress").hidden = true;
        return !stop.hidden;
      };
      await kff.serve(serial, folder(handle), device, again, goesOn, onEvent);
    }));
  stop.hidden = true;
  $("serve-device").disabled = false;
}

const isDisk = (name) => /\.(d64|d71|d81)$/i.test(name);

function openDisks(images) {
  disks = images;
  const select = $("disk-select");
  select.replaceChildren(...images.map((f, i) => new Option(f.name, i)));
  select.disabled = images.length < 2;
  $("disk").hidden = !images.length;
  $("disk-save").hidden = true;
}

/** Shows the disk that is in the drive now. */
function changeDisk() {
  const disk = disks[Number($("disk-select").value)];
  listProgram(disk);
  $("disk-save").hidden = !disk.changed;
  update();
}

/** Disk images as drive 8, until Stop. */
async function startDisks(runs) {
  const stop = $("disk-stop");
  const restart = $("disk-restart");
  let again = false;
  restart.onclick = () => {
    again = true;
    stop.hidden = true;
  };
  $("disk-write").disabled = true;
  do {
    again = false;
    await transfer("Disk drive 8", async () => {
      if (running) await serial.reset();
      running = "unknown"; // only a reset ends it
      stop.hidden = restart.hidden = false;
      const inserted = () => {
        $("progress").hidden = true;
        return stop.hidden ? undefined : Number($("disk-select").value);
      };
      const changed = (at, data) => {
        disks[at].data = data;
        disks[at].changed = true;
        changeDisk();
      };
      await kff.serveDisks(serial, disks.map((d) => d.name), disks.map((d) => d.data), runs,
        $("disk-write").checked, inserted, changed, onEvent);
    });
    stop.hidden = restart.hidden = true;
  } while (again && serial.port);
  $("disk-write").disabled = false;
}

function saveDisk() {
  const disk = disks[Number($("disk-select").value)];
  download(disk.name, disk.data);
  disk.changed = false;
  $("disk-save").hidden = true;
}

function listProgram(chosen) {
  file = chosen;
  $("run").hidden = false;
  $("file-name").textContent = file.name;
  const table = $("entries");
  table.replaceChildren();
  if (/\.(d64|d71|d81|t64)$/i.test(file.name)) {
    for (const entry of kff.listFiles(file.name, file.data)) {
      const row = table.insertRow();
      row.insertCell().textContent = entry.blocks;
      row.insertCell().textContent = entry.name;
      row.insertCell().textContent = entry.type;
      const cell = row.insertCell();
      if (entry.runnable) {
        const button = document.createElement("button");
        button.textContent = "Run";
        button.dataset.needs = "port";
        button.addEventListener("click", () => run(entry.name));
        cell.append(button);
      }
    }
  }
  $("loaded").hidden = false;
}

// ---- links ----

/** Opens the release after # in the address. It does not run it: anybody can make a link. */
async function openLink() {
  const address = location.hash.slice(1);
  if (!/^https:\/\//i.test(address)) return;
  const source = $("source");
  source.href = address;
  source.textContent = address;
  $("from").hidden = false;
  status("Getting the file...");
  try {
    const response = await fetch(`${RELAY}?url=${encodeURIComponent(address)}`, {
      referrerPolicy: "no-referrer",
      signal: AbortSignal.timeout(60_000),
    });
    if (!response.ok) throw new Error(await response.text());
    const name = decodeURIComponent(response.headers.get("X-File-Name"));
    status(`Got ${name}`);
    await choose([new File([await response.blob()], name)]);
  } catch (error) {
    status(`The link cannot be opened: ${error.message}`, true);
    return;
  }
  await reconnect();
}

/** Connects to a cartridge that the user has allowed before. */
async function reconnect() {
  if (serial.port || !("serial" in navigator)) return;
  const ports = await navigator.serial.getPorts();
  const port = ports.find((p) => p.getInfo().usbVendorId === FILTER.usbVendorId);
  if (!port) return;
  try {
    await serial.open(port);
    status("Connected");
  } catch {
    status("The cartridge is in use. Close other kff-rs tabs, then press Connect", true);
  }
  update();
}

// ---- wiring ----

async function connect() {
  if (serial.port) {
    await serial.close();
    running = null;
    status("Disconnected");
  } else {
    try {
      await serial.open(await Serial.request());
      status("Connected");
    } catch (error) {
      if (error.name !== "NotFoundError") status(error.message, true);
    }
  }
  update();
}

function wire() {
  $("connect").addEventListener("click", connect);
  $("reset").addEventListener("click", reset);
  $("cancel").addEventListener("click", () => serial.cancel());

  $("file").addEventListener("change", (e) => e.target.files.length && choose(e.target.files));
  const drop = $("drop");
  drop.addEventListener("dragover", (e) => {
    e.preventDefault();
    drop.classList.add("over");
  });
  drop.addEventListener("dragleave", () => drop.classList.remove("over"));
  drop.addEventListener("drop", async (e) => {
    e.preventDefault();
    drop.classList.remove("over");
    const before = file;
    await choose(e.dataTransfer.files);
    // A single program needs no choice, so it runs at once.
    if (!file || file === before || !/\.(prg|p00|crt)$/i.test(file.name)) return;
    if (serial.port) run(undefined);
    else status("Connect the cartridge, then press Run");
  });
  $("run").addEventListener("click", () => run(undefined));
  addEventListener("beforeunload", (e) => disks.some((d) => d.changed) && e.preventDefault());
  $("disk-run").addEventListener("click", () => startDisks(true));
  $("disk-start").addEventListener("click", () => startDisks(false));
  $("disk-stop").addEventListener("click", () => ($("disk-stop").hidden = true));
  $("disk-select").addEventListener("change", changeDisk);
  $("disk-save").addEventListener("click", saveDisk);
  $("mode").addEventListener("change", convert);
  $("show").addEventListener("click", () =>
    transfer(`Show ${file.name}`, () => play("show", (again) => picture.show(serial, again, onEvent))));
  $("sid-play").addEventListener("click", playSong);
  for (const [id, command] of [["sid-previous", "p"], ["sid-next", "n"],
    ["sid-previous-file", "b"], ["sid-next-file", "f"]]) {
    $(id).addEventListener("click", () => changeSong(command));
  }
  $("serve-start").addEventListener("click", startServe);
  $("serve-stop").addEventListener("click", () => ($("serve-stop").hidden = true));
  $("serve-device").addEventListener("change", (e) => {
    for (const el of document.querySelectorAll(".device")) el.textContent = e.target.value;
  });
  const folders = "showDirectoryPicker" in window;
  $("serve-start").hidden = !folders;
  $("serve-unsupported").hidden = folders;
  $("acid-start").addEventListener("click", startAcid);
  $("acid-stop").addEventListener("click", () => acid.stop());
  $("acid-save").addEventListener("click", saveAcid);
  $("acid-pattern").addEventListener("change", (e) => {
    acid.choose(Number(e.target.value));
    drawAcid();
  });

  $("send").addEventListener("submit", async (event) => {
    event.preventDefault();
    if (working || !serial.port) return;
    const text = $("input").value + "\n";
    const petscii = $("view").value === "petscii";
    const bytes = petscii ? kff.textToPetscii(text) : new TextEncoder().encode(text);
    try {
      await serial.write(bytes, 5000);
      $("input").value = "";
    } catch (error) {
      status(error.message, true);
    }
  });
  $("view").addEventListener("change", () => {
    $("output").textContent = log.map(render).join("");
  });
  $("save-log").addEventListener("click", () => download("kff-log.bin", new Blob(log)));
  $("clear").addEventListener("click", () => {
    log = [];
    logSize = 0;
    $("output").textContent = "";
  });

  $("start-helper").addEventListener("click", () =>
    transfer("Start helper", async () =>
      kff.run(serial, "ef3usb.prg", await downloadHelper(), undefined, onEvent)));
  onPick("helper", (f) =>
    transfer("Start helper", () => kff.run(serial, f.name, f.data, undefined, onEvent)));
  $("execute").addEventListener("click", () =>
    transfer("Run through helper", () => kff.execute(serial, file.name, file.data, onEvent)));
  $("copy").addEventListener("click", () =>
    transfer("Copy to drive", () => kff.copy(serial, file.name, file.data, onEvent)));
  $("xfer").addEventListener("click", () =>
    transfer("Receive files", () => kff.xfer(serial, $("p00").checked, download, onEvent)));
  onPick("disk-file", (f) => {
    if (!confirm(`Overwrite the floppy in the C64 drive with ${f.name}?`)) return;
    return transfer("Write disk", () =>
      kff.writeDisk(serial, f.data, $("kernal").checked, $("verify").checked, onEvent));
  });
  $("read-disk").addEventListener("click", () =>
    transfer("Read disk", async () => {
      const format = $("disk-format").value;
      const image = await kff.readDisk(serial, format, $("kernal").checked, onEvent);
      download(format === "d81" ? "disk.d81" : "disk.d64", image);
    }));
  $("format").addEventListener("click", () => {
    if (!confirm("Erase the floppy in the C64 drive?")) return;
    transfer("Format", () => kff.formatDisk(serial, $("disk-format").value === "d64-40"));
  });
  onPick("tap-file", (f) => transfer("Write tape", () => kff.tapWrite(serial, f.data, onEvent)));
  $("tap-read").addEventListener("click", () =>
    transfer("Read tape", async () => download("tape.tap", await kff.tapRead(serial, onEvent))));
  $("test").addEventListener("click", () =>
    transfer("Test link (restart the C64 afterwards)", () => kff.testLink(serial, onEvent)));
}

await init();
wire();
openAcid();
setInterval(showTime, 250);
if (!("serial" in navigator)) $("unsupported").hidden = false;
update();
addEventListener("hashchange", openLink);
openLink();
