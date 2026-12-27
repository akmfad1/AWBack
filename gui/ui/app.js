"use strict";
const { core: { invoke }, event: { listen }, window: tauriWindow, dialog } = window.__TAURI__;
const $ = (id) => document.getElementById(id);
const root = document.documentElement;

const DAYS = [["SAT", "Saturday", "شنبه"], ["SUN", "Sunday", "یکشنبه"], ["MON", "Monday", "دوشنبه"], ["TUE", "Tuesday", "سه‌شنبه"],
  ["WED", "Wednesday", "چهارشنبه"], ["THU", "Thursday", "پنجشنبه"], ["FRI", "Friday", "جمعه"]];
const LATE_AFTER_DAYS = 7;
const ERASE_WORD = "پاک شود";

// Kept between runs. `last` is the time of the newest backup, to be shown while its disk is not connected.
const settings = { to: "", source: "C", keep: 3, last: "", ...JSON.parse(localStorage.settings ?? "{}") };
const save = (changes) => {
  Object.assign(settings, changes);
  localStorage.settings = JSON.stringify(settings);
};

let drives = { volumes: [], disks: [], system: "C" };
let state = null; // answer of `backups`, or null if there is no destination yet
let job = null; // { kind, title, done, percent, text, started }
let page = "home";

/* ---------- text ---------- */

const number = new Intl.NumberFormat("fa-IR", { maximumFractionDigits: 1 });
const persianDigits = (s) => String(s).replace(/\d/g, (d) => "۰۱۲۳۴۵۶۷۸۹"[d]);
const latinDigits = (s) => s.replace(/[۰-۹]/g, (d) => "۰۱۲۳۴۵۶۷۸۹".indexOf(d));

function size(bytes) {
  const units = ["بایت", "کیلوبایت", "مگابایت", "گیگابایت", "ترابایت"];
  let unit = 0;
  while (bytes >= 1000 && unit < units.length - 1) {
    bytes /= 1024;
    unit++;
  }
  return `${number.format(bytes >= 100 ? Math.round(bytes) : bytes)} ${units[unit]}`;
}

const format = (options) => {
  const formatter = new Intl.DateTimeFormat("fa-IR", options);
  return (date) => formatter.format(date);
};
const weekday = format({ weekday: "long" });
const dayMonth = format({ day: "numeric", month: "long" });
const shortDate = format({ year: "numeric", month: "2-digit", day: "2-digit" });
const clock = format({ hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

/** The name of a backup is its local time, such as "2026-12-27 20:00:01". */
const timeOf = (name) => new Date(name.replace(" ", "T"));
const when = (date) => `${weekday(date)} ${dayMonth(date)}، ساعت ${clock(date)}`;

function daysAgo(date) {
  const midnight = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
  return Math.round((midnight(new Date()) - midnight(date)) / 864e5);
}
const ago = (days) => (days <= 0 ? "امروز" : days === 1 ? "دیروز" : `${number.format(days)} روز پیش`);

/** What to do about the errors a user can solve; the program's own text is always shown below it. */
const ERRORS = [
  [/run this command as administrator/, "برنامه باید با دسترسی Administrator باز شود."],
  [/Windows PE add-on/, "اول «Windows PE add-on for the Windows ADK» را از سایت مایکروسافت نصب کنید."],
  [/already exists; choose another/, "فایلی با همین نام در آن پوشه هست. پوشه دیگری انتخاب کنید؛ چیزی رونویسی نشد."],
  [/chosen from two folders/, "دو مورد هم‌نام از دو پوشه انتخاب شده است. هر کدام را جدا به پوشه خودش برگردانید."],
  [/on the drive being backed up/, "پشتیبان را نمی‌شود روی همان درایو گذاشت. درایو دیگری انتخاب کنید."],
  [/is FAT32/, "قالب دیسک مقصد FAT32 است و فایل بزرگ نمی‌پذیرد. دیسکی با قالب NTFS یا exFAT لازم است."],
  [/not an NTFS drive/, "فقط درایوهای NTFS پشتیبان‌گیری می‌شوند."],
  [/disks have changed/, "دیسک‌ها عوض شده‌اند. فلش را دوباره انتخاب کنید."],
  [/No space|not enough space|disk full/i, "دیسک مقصد جای خالی ندارد."],
];

function note(title, raw = "", action = null) {
  const box = $("note");
  const body = element("div", {}, element("strong", { textContent: title }));
  if (raw) body.append(element("pre", { textContent: raw, dir: "ltr" }));
  box.replaceChildren(body);
  if (action) box.append(element("button", { textContent: action[0], onclick: action[1] }));
  box.append(element("button", { textContent: "بستن", onclick: () => (box.hidden = true) }));
  box.hidden = true;
  requestAnimationFrame(() => (box.hidden = false));
}

function failed(title, error) {
  const known = ERRORS.find(([pattern]) => pattern.test(error));
  note(known ? `${title} ${known[1]}` : title, String(error));
}

/* ---------- small DOM helpers ---------- */

function element(tag, properties = {}, ...children) {
  const node = Object.assign(document.createElement(tag), properties);
  node.append(...children);
  return node;
}

function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.innerHTML = `<use href="#i-${name}"/>`;
  return svg;
}

const quiet = (text, onclick) => element("button", { className: "quiet", textContent: text, onclick, disabled: !!job });

/* ---------- home ---------- */

async function refresh() {
  drives = await invoke("drives");
  try {
    state = settings.to ? await invoke("backups", { to: settings.to, source: settings.source }) : null;
    if (state?.backups.length) save({ last: state.backups.at(-1).name });
  } catch (error) {
    state = { connected: true, size: 0, backups: [], broken: true };
    failed("فایل پشتیبان خوانده نشد.", error);
  }
  render();
}

/** Colour, headline and detail for the present condition. */
function status() {
  if (job) return ["busy", job.title, job.text];
  if (!state) return ["alarm", "هنوز پشتیبانی ندارید.", "یک دیسک اکسترنال وصل کنید و پوشه‌ای روی آن انتخاب کنید."];
  if (!state.connected) {
    const last = settings.last ? `آخرین پشتیبان: ${when(timeOf(settings.last))}.` : "";
    return ["alarm", "دیسک پشتیبان وصل نیست.", `${last} دیسک را وصل کنید تا نسخه‌ها دیده شوند.`];
  }
  if (state.broken) return ["alarm", "فایل پشتیبان خوانده نمی‌شود.", "شاید برنامه دیگری مشغول نوشتن آن است، یا فایل خراب است."];
  const newest = state.backups.at(-1);
  if (state.failure) return ["alarm", "آخرین پشتیبان ناموفق بود.", state.failure];
  if (!newest) return ["alarm", "هنوز پشتیبانی ندارید.", "اولین بار کل درایو خوانده می‌شود و چند ساعت طول می‌کشد. رایانه را روشن بگذارید."];
  const date = timeOf(newest.name);
  const days = daysAgo(date);
  const detail = `${when(date)}. ${number.format(state.backups.length)} نسخه در یک فایل ${size(state.size)}ی.`;
  return days > LATE_AFTER_DAYS
    ? ["late", `${number.format(days)} روز است پشتیبان نگرفته‌اید.`, detail]
    : ["safe", `${ago(days)} ذخیره شد.`, detail];
}

function render() {
  const [colour, headline, detail] = status();
  root.dataset.state = colour;
  $("headline").textContent = headline;
  $("detail").textContent = detail;
  $("detail").dir = state?.failure === detail ? "ltr" : "rtl";
  $("idle").hidden = !!job;
  $("busy").hidden = !job;
  // Stopping these half-way leaves an unusable USB disk or a large temporary file.
  $("cancel").hidden = !["backup", "verify", "extract"].includes(job?.kind);

  const sources = drives.volumes.filter((v) => v.fs === "NTFS");
  $("source").replaceChildren(...sources.map((v) => new Option(`${v.letter}:`, v.letter)));
  $("source").value = settings.source;
  $("to").firstElementChild.textContent = settings.to || "انتخاب پوشه…";
  $("to").title = settings.to;
  $("to").firstElementChild.dir = settings.to ? "ltr" : "rtl";
  $("keep").replaceChildren(...[1, 2, 3, 4, 5, 7, 10, 14, 30].map((n) => new Option(number.format(n), n)));
  $("keep").value = settings.keep;
  const usable = state?.connected && state.backups.length > 0;
  $("backup").textContent = settings.to ? "پشتیبان بگیر" : "انتخاب پوشه پشتیبان";
  $("backup").disabled = !!settings.to && !state?.connected;
  $("verify").hidden = $("compact").hidden = !usable;

  renderLayers();
  renderProgress();
}

function layer(depth, ...children) {
  const item = element("li", {}, ...children);
  // Older layers are deeper and darker; the text turns light when the ink no longer reads well.
  const drop = [0.06, 0.12, 0.31, 0.37, 0.42, 0.46][Math.min(depth, 5)];
  item.style.setProperty("--layer", `oklch(from var(--ground) calc(l - ${drop}) c h)`);
  item.style.setProperty("--on-layer", depth > 1 ? "var(--sheet)" : "var(--ink)");
  return item;
}

function renderLayers() {
  const list = $("layers");
  const opened = list.querySelector("li.open")?.dataset.index;
  const layers = [];
  if (job?.kind === "backup") {
    const growing = layer(0, element("strong", { textContent: "نسخه تازه" }), element("small", { textContent: "در حال نشستن روی نسخه‌های قبلی" }));
    growing.className = "growing";
    layers.push(growing);
  }
  const backups = [...(state?.backups ?? [])].reverse();
  for (const backup of backups) {
    const date = timeOf(backup.name);
    const actions = element("div", { className: "row", hidden: true });
    const showActions = () => actions.replaceChildren(
      quiet("دیدن فایل‌ها", () => openVersion(backup.index)),
      quiet("حذف", () => actions.replaceChildren(
        element("span", { textContent: "این نسخه برای همیشه حذف شود؟" }),
        quiet("حذف شود", () => start({ kind: "delete", image: state.image, index: backup.index })),
        quiet("نه", showActions))));
    showActions();
    const face = element("button", { className: "face", ariaExpanded: "false" },
      element("strong", { textContent: `${weekday(date)} ${dayMonth(date)}` }),
      element("small", { textContent: `ساعت ${clock(date)}، ${size(backup.bytes)}` }));
    const item = layer(layers.length, face, actions);
    item.dataset.index = backup.index;
    face.onclick = () => {
      const open = !item.classList.contains("open");
      for (const other of list.children) toggle(other, other === item && open);
    };
    layers.push(item);
  }
  if (!layers.length) layers.push(layer(0, element("strong", { textContent: "اولین نسخه این‌جا می‌نشیند" })));
  list.replaceChildren(...layers);
  for (const item of layers) if (item.dataset.index && item.dataset.index === opened) toggle(item, true);
}

function toggle(item, open) {
  item.classList.toggle("open", open);
  item.querySelector(".face")?.setAttribute("aria-expanded", open);
  const actions = item.querySelector(".row");
  if (actions) actions.hidden = !open;
}

/* ---------- jobs ---------- */

const JOBS = {
  backup: ["در حال پشتیبان‌گیری", "پشتیبان گرفته و سلامتش بررسی شد.", "پشتیبان گرفته نشد."],
  verify: ["در حال بررسی سلامت", "فایل پشتیبان سالم است.", "بررسی سلامت ناموفق بود."],
  compact: ["در حال آزاد کردن فضا", "فضای نسخه‌های حذف‌شده آزاد شد.", "فضا آزاد نشد."],
  delete: ["در حال حذف نسخه", "نسخه حذف شد.", "نسخه حذف نشد."],
  extract: ["در حال بازگرداندن فایل‌ها", "فایل‌ها بازگردانده شد.", "فایل‌ها بازگردانده نشد."],
  schedule: ["در حال ذخیره زمان‌بندی", "زمان‌بندی ذخیره شد.", "زمان‌بندی ذخیره نشد."],
  unschedule: ["در حال خاموش کردن زمان‌بندی", "زمان‌بندی خاموش شد.", "زمان‌بندی خاموش نشد."],
  usb: ["در حال ساخت فلش نجات", "فلش نجات آماده است. یک بار رایانه را با آن روشن کنید تا مطمئن شوید.", "فلش نجات ساخته نشد."],
};

const PHASES = [
  [/^Scanning/, "فهرست کردن فایل‌ها"],
  [/^Archiving/, "ذخیره فایل‌ها"],
  [/^Verifying/, "بررسی سلامت"],
  [/^Extracting/, "بیرون آوردن فایل‌ها"],
  [/^Copying WinPE/, "کپی فایل‌های راه‌انداز"],
];
const UNITS = { bytes: "بایت", KiB: "کیلوبایت", MiB: "مگابایت", GiB: "گیگابایت", TiB: "ترابایت" };

async function start(request) {
  if (job) return note("یک کار دیگر هنوز در حال انجام است.");
  $("note").hidden = true;
  job = { kind: request.kind, request, title: JOBS[request.kind][0], text: "", phase: "", percent: null };
  render();
  try {
    await invoke("start", { job: request });
  } catch (error) {
    job = null;
    render();
    failed(JOBS[request.kind][2], error);
  }
}

listen("job", ({ payload: line }) => {
  if (!job) return;
  const phase = PHASES.find(([pattern]) => pattern.test(line))?.[1];
  if (phase && phase !== job.phase) Object.assign(job, { phase, percent: null, since: Date.now() });
  const progress = line.match(/([\d.]+) (\w+) of ([\d.]+) (\w+) \((\d+)%\)/);
  const scanned = line.match(/([\d.]+) (\w+) scanned \((\d+) files/);
  if (progress) {
    const [, done, doneUnit, total, totalUnit, percent] = progress;
    job.percent = Number(percent);
    job.text = `${job.phase}: ${persianDigits(done)} ${UNITS[doneUnit]} از ${persianDigits(total)} ${UNITS[totalUnit]}${remaining()}`;
  } else if (scanned) {
    job.text = `${job.phase}: ${number.format(scanned[3])} فایل، ${persianDigits(scanned[1])} ${UNITS[scanned[2]]}`;
  } else if (phase) {
    job.text = phase;
  }
  renderProgress();
});

function remaining() {
  const seconds = (Date.now() - job.since) / 1000;
  if (seconds < 20 || job.percent < 2) return "";
  const minutes = Math.ceil((seconds * (100 - job.percent)) / job.percent / 60);
  const text = minutes < 60 ? `${number.format(minutes)} دقیقه` : `${number.format(Math.round(minutes / 6) / 10)} ساعت`;
  return `، حدود ${text} مانده`;
}

function renderProgress() {
  const known = job?.percent != null;
  root.style.setProperty("--p", `${job?.percent ?? 0}%`);
  $("percent").hidden = !known;
  $("strip").hidden = !job || page === "home";
  if (!job) return;
  $("detail").textContent = job.text;
  $("percent").textContent = known ? `${number.format(job.percent)}٪` : "";
  $("strip").textContent = known ? `${job.title}، ${number.format(job.percent)}٪` : job.title;
}

listen("job-end", async ({ payload: [ok, output] }) => {
  const { kind, request, cancelled } = job;
  job = null;
  if (cancelled) note("کار لغو شد. نسخه‌های قبلی دست نخورده‌اند.");
  else if (!ok) failed(JOBS[kind][2], output);
  else if (kind === "extract") {
    choose(null);
    note(JOBS[kind][1], "", ["باز کردن پوشه", () => invoke("show_folder", { path: request.to })]);
  } else note(JOBS[kind][1]);
  await refresh();
  show(page);
});

listen("close-refused", () => note("کار هنوز تمام نشده است. پنجره را کوچک کنید، یا اول کار را لغو کنید."));

/* ---------- files ---------- */

let version = null;
let folder = "\\";
let request = 0;
const chosen = new Set();

function openVersion(index) {
  if (index !== version) {
    version = index;
    folder = "\\";
    choose(null);
  }
  $("search").value = "";
  show("browse");
}

function choose(path, on) {
  if (path === null) chosen.clear();
  else if (on) chosen.add(path);
  else chosen.delete(path);
  $("chosen").hidden = !chosen.size;
  $("chosen").firstElementChild.textContent = `${number.format(chosen.size)} مورد انتخاب شد`;
}

async function renderFiles() {
  const box = $("files");
  const backups = state?.backups ?? [];
  const usable = backups.length > 0 && !job;
  $("version").parentElement.hidden = $("crumbs").hidden = !usable;
  if (!usable) {
    $("chosen").hidden = true;
    box.replaceChildren(element("p", { className: "empty", textContent: job ? "تا پایان کار جاری، نسخه‌ها باز نمی‌شوند." : "هنوز نسخه‌ای برای دیدن نیست. اول از صفحه خانه پشتیبان بگیرید." }));
    return;
  }
  if (!backups.some((b) => b.index === version)) version = backups.at(-1).index;
  $("version").replaceChildren(...[...backups].reverse().map((b) => new Option(when(timeOf(b.name)), b.index)));
  $("version").value = version;

  const search = $("search").value.trim();
  renderCrumbs(search);
  const mine = ++request;
  const waiting = setTimeout(() => box.replaceChildren(element("p", { className: "empty", textContent: "در حال خواندن فهرست فایل‌ها…" })), 250);
  try {
    const files = await invoke("files", { image: state.image, index: version, folder, search });
    if (mine !== request) return;
    const rows = files.map((file) => fileRow(file, !!search));
    if (!rows.length) rows.push(element("p", { className: "empty", textContent: search ? "فایلی با این نام پیدا نشد." : "این پوشه خالی است." }));
    if (search && files.length === 500) rows.push(element("p", { className: "empty", textContent: "۵۰۰ مورد اول نشان داده شد. نام دقیق‌تری بنویسید." }));
    box.replaceChildren(...rows);
    box.scrollTop = 0;
  } catch (error) {
    if (mine === request) box.replaceChildren();
    failed("فهرست فایل‌ها خوانده نشد.", error);
  } finally {
    clearTimeout(waiting);
  }
}

function renderCrumbs(search) {
  if (search) return $("crumbs").replaceChildren(element("button", { textContent: "پایان جست‌وجو", onclick: () => goTo("\\") }));
  const parts = folder.split("\\").filter(Boolean);
  const crumbs = [element("button", { textContent: `${settings.source}:`, dir: "ltr", onclick: () => goTo("\\") })];
  parts.forEach((part, i) => crumbs.push(icon("next"),
    element("button", { textContent: part, dir: "auto", onclick: () => goTo("\\" + parts.slice(0, i + 1).join("\\")) })));
  $("crumbs").replaceChildren(...crumbs);
}

function goTo(path) {
  folder = path;
  $("search").value = "";
  renderFiles();
}

function fileRow(file, withFolder) {
  const cut = file.path.lastIndexOf("\\");
  const name = file.path.slice(cut + 1);
  const check = element("input", { type: "checkbox", checked: chosen.has(file.path), ariaLabel: `انتخاب ${name}` });
  check.onchange = () => choose(file.path, check.checked);
  const label = element("button", { className: "name", title: name },
    element("bdi", { textContent: name, dir: "ltr" })); // as Explorer shows it
  if (withFolder) label.append(element("small", { textContent: file.path.slice(0, cut) || "\\", dir: "ltr" }));
  label.onclick = () => (file.dir ? goTo(file.path) : check.click());
  return element("div", { className: file.dir ? "file dir" : "file" }, check, icon(file.dir ? "dir" : "file"), label,
    element("span", { textContent: file.dir ? "" : size(file.size) }),
    element("span", { textContent: shortDate(new Date(file.modified * 1000)) }));
}

/* ---------- schedule ---------- */

function dayChoices() {
  const choice = (value, text) => element("label", { className: "choice" },
    element("input", { type: "radio", name: "day", value, checked: !value }), element("span", { textContent: text }));
  $("days").replaceChildren(choice("", "هر روز"), ...DAYS.map(([short, , persian]) => choice(short, persian)));
}

async function renderSchedule() {
  const task = await invoke("schedule", { source: settings.source });
  const day = DAYS.find(([, english]) => english === task?.day);
  $("scheduled").textContent = task
    ? `${day ? `هر ${day[2]}` : "هر روز"} ساعت ${persianDigits(task.time)}`
    : "زمان‌بندی خاموش است";
  if (task) {
    $("time").value = task.time;
    $("days").querySelector(`[value="${day?.[0] ?? ""}"]`).checked = true;
  }
  $("remove-schedule").hidden = !task;
  $("save-schedule").disabled = !settings.to || !!job;
  $("save-schedule").textContent = settings.to ? "ذخیره زمان‌بندی" : "اول در خانه پوشه پشتیبان را انتخاب کنید";
}

$("save-schedule").onclick = () => {
  const parts = latinDigits($("time").value).trim().match(/^(\d{1,2}):(\d{2})$/);
  if (!parts || parts[1] > 23 || parts[2] > 59) {
    $("time").focus();
    return note("ساعت را مثل 20:30 بنویسید.");
  }
  const { to, source, keep } = settings;
  const day = $("days").querySelector(":checked").value || null;
  start({ kind: "schedule", to, source, keep, time: `${parts[1].padStart(2, "0")}:${parts[2]}`, day });
};
$("remove-schedule").onclick = () => start({ kind: "unschedule", source: settings.source });

/* ---------- rescue USB disk ---------- */

let stick = null;

function renderSticks() {
  const holdsBackups = drives.volumes.find((v) => v.letter === settings.to[0]?.toUpperCase())?.disk;
  const system = drives.volumes.find((v) => v.letter === drives.system)?.disk;
  const sticks = drives.disks.filter((d) => d.usb && d.number !== system);
  stick = sticks.find((d) => d.number === stick?.number && d.model === stick.model && d.size === stick.size) ?? null;
  const rows = sticks.map((d) => {
    const used = d.number === holdsBackups;
    const volumes = drives.volumes.filter((v) => v.disk === d.number)
      .map((v) => `${v.letter}: ${v.label} (${size(v.size - v.free)} پر)`).join("، ");
    const input = element("input", { type: "radio", name: "stick", disabled: used, checked: d === stick });
    input.onchange = () => {
      stick = d;
      renderErase();
    };
    return element("label", { className: "choice" }, input, element("span", {}, element("bdi", { textContent: d.model || "USB" }), `، ${size(d.size)}`,
      element("small", { textContent: used ? "دیسک پشتیبان شماست؛ قابل انتخاب نیست." : volumes || "بدون درایو" })));
  });
  if (!rows.length) rows.push(element("p", { className: "lead", textContent: "فلشی وصل نیست. وصل کنید؛ خودش این‌جا دیده می‌شود." }));
  $("sticks").replaceChildren(...rows);
  renderErase();
}

function renderErase() {
  $("erase").hidden = !stick || !!job;
  if (!stick) return;
  $("erase").firstElementChild.replaceChildren("همه فایل‌های ", element("bdi", { textContent: stick.model || "USB" }), ` (${size(stick.size)}) پاک می‌شود و برنمی‌گردد. برای ادامه بنویسید «${ERASE_WORD}».`);
  $("make-usb").disabled = $("erase-word").value.trim() !== ERASE_WORD;
}

$("erase-word").oninput = renderErase;
$("make-usb").onclick = () => {
  $("erase-word").value = "";
  start({ kind: "usb", disk: stick.number, model: stick.model, size: stick.size });
};

// Notices a USB disk or the backup disk being connected or removed.
setInterval(async () => {
  if (job || document.hidden || !["home", "usb"].includes(page)) return;
  const now = await invoke("drives");
  const key = (d) => JSON.stringify([d.disks, d.volumes.map((v) => [v.letter, v.disk, v.fs])]);
  if (key(now) === key(drives)) return;
  await refresh();
  if (page === "usb") renderSticks();
}, 3000);

/* ---------- pages and buttons ---------- */

function show(name) {
  page = name;
  for (const section of document.querySelectorAll("main > section")) section.hidden = section.id !== name;
  for (const button of document.querySelectorAll("nav button")) {
    if (button.dataset.page === name) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  renderProgress();
  if (name === "browse") renderFiles();
  if (name === "schedule") renderSchedule();
  if (name === "usb") renderSticks();
}

async function chooseFolder(title) {
  return dialog.open({ directory: true, title });
}

async function chooseDestination() {
  const to = await chooseFolder("پوشه پشتیبان");
  if (!to) return;
  save({ to, last: "" });
  await refresh();
}

for (const button of document.querySelectorAll("nav button")) button.onclick = () => show(button.dataset.page);
for (const button of document.querySelectorAll("[data-window]")) {
  button.onclick = () => tauriWindow.getCurrentWindow()[button.dataset.window]();
}
$("source").onchange = () => {
  save({ source: $("source").value, last: "" });
  refresh();
};
$("keep").onchange = () => save({ keep: Number($("keep").value) });
$("to").onclick = chooseDestination;
$("backup").onclick = () => {
  const { to, source, keep } = settings;
  if (!to) return chooseDestination();
  start({ kind: "backup", to, source, keep });
};
$("verify").onclick = () => start({ kind: "verify", image: state.image });
$("compact").onclick = () => start({ kind: "compact", image: state.image });
$("cancel").onclick = () => {
  job.cancelled = true;
  invoke("cancel");
};
$("version").onchange = () => {
  version = Number($("version").value);
  choose(null);
  renderFiles();
};
let typing;
$("search").oninput = () => {
  clearTimeout(typing);
  typing = setTimeout(renderFiles, 300);
};
$("unchoose").onclick = () => {
  choose(null);
  renderFiles();
};
$("extract").onclick = async () => {
  const to = await chooseFolder("فایل‌ها کجا گذاشته شوند؟");
  if (to) start({ kind: "extract", image: state.image, index: version, to, paths: [...chosen] });
};
document.addEventListener("contextmenu", (event) => event.preventDefault());

dayChoices();
show("home");
refresh();
