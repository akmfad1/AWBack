"use strict";
const { app: { getVersion }, core: { invoke }, event: { listen }, window: tauriWindow, webview, dpi, dialog } = window.__TAURI__;
const $ = (id) => document.getElementById(id);
const root = document.documentElement;

const DAYS = [["SAT", t`شنبه`], ["SUN", t`یکشنبه`], ["MON", t`دوشنبه`], ["TUE", t`سه‌شنبه`], ["WED", t`چهارشنبه`], ["THU", t`پنجشنبه`], ["FRI", t`جمعه`]];
const EVENTS = [["connect", t`وصل شدن دیسک`], ["logon", t`ورود به ویندوز`], ["lock", t`قفل شدن رایانه`]];
const ERASE_WORD = t`پاک شود`;

const DRIVE_PLAN = {
  drive: true, id: "C", source: "C", folders: [], to: "", exclude: [], keep: 3, keepDays: false, keepFirst: false, maxGb: null, compact: false, cloud: [], verify: false,
  repeat: "", times: ["20:00"], every: null, days: [], date: null, wake: true, on: [], before: "", after: "", last: "",
  compression: "normal", lowPriority: false, retry: 0, retryWait: 5, shutdown: false,
  quiet: "", // kind of the warning that was closed
};
const FOLDER_PLAN = { ...DRIVE_PLAN, drive: false, id: "", source: "", keep: 7, keepDays: true, compact: true };

// Kept between runs. `last` is the time of the newest backup, to be shown while its disk is not connected.
// Older versions also kept a proposal for drive C: that was never set up; it has no destination.
const plans = (JSON.parse(localStorage.plans ?? "null") ?? [oldPlan()]).filter((p) => p.to)
  .map((p) => ({ ...DRIVE_PLAN, source: p.drive === false ? "" : p.id, ...p }));
let plan = plans.find((p) => p.id === localStorage.plan) ?? plans[0]; // undefined while there is no backup

/** Version 0.1.0 had one backup, of a drive. */
function oldPlan() {
  const { source = "C", to = "", keep = 3, last = "" } = JSON.parse(localStorage.settings ?? "{}");
  return { id: source, to, keep, last };
}

// Settings of the program itself. Whether it opens at sign-in is kept by Windows, as a task.
const app = { lang: "fa", theme: "", zoom: 1, late: 7, stay: false, ...JSON.parse(localStorage.app ?? "{}") };

const windowsIsDark = matchMedia("(prefers-color-scheme: dark)");
const isDark = () => (app.theme ? app.theme === "dark" : windowsIsDark.matches);

function useApp() {
  localStorage.app = JSON.stringify(app);
  root.style.colorScheme = app.theme; // empty: as Windows is set
  $("theme").replaceChildren(icon(isDark() ? "moon" : "sun"));
  $("theme").title = $("theme").ariaLabel = isDark() ? t`ظاهر روشن` : t`ظاهر تیره`;
  webview.getCurrentWebview().setZoom(app.zoom);
  fitWindow();
  invoke("stay_after_close", { on: app.stay });
}

/** The smallest size of tauri.conf.json, for larger text. */
async function fitWindow() {
  const frame = tauriWindow.getCurrentWindow();
  const [width, height] = [880 * app.zoom, 600 * app.zoom];
  await frame.setMinSize(new dpi.LogicalSize(width, height));
  const now = (await frame.innerSize()).toLogical(await frame.scaleFactor());
  if (now.width < width || now.height < height) await frame.setSize(new dpi.LogicalSize(Math.max(now.width, width), Math.max(now.height, height)));
}

function savePlans() {
  localStorage.plans = JSON.stringify(plans);
  localStorage.plan = plan?.id ?? "";
}

function usePlan(next) {
  plan = next;
  savePlans();
  version = null;
  folder = "\\";
  choose(null);
  draft = null;
  marked = null;
  state = states.get(plan?.id) ?? null;
}

/** A drive without a name of its own goes by its letter. */
const planName = (p) => (p.id === p.source ? `${p.id}:` : p.id);

let drives = { volumes: [], disks: [], system: "C" };
const states = new Map(); // by the id of a plan: answer of `backups`
let state = null; // the one of `plan`
let job = null; // { kind, request, after, title, started, phase, text, percent, step, since, samples }
let page = "home";
let clouds = []; // storages that are connected: { kind, place, options }
let marked = null; // names of the versions to delete, while they are being chosen

/* ---------- text ---------- */

const number = new Intl.NumberFormat(english ? "en-US" : "fa-IR", { maximumFractionDigits: 1 });
const DIGITS = "۰۱۲۳۴۵۶۷۸۹";
const ownDigits = (s) => (english ? String(s) : String(s).replace(/\d/g, (d) => DIGITS[d]));
const latinDigits = (s) => s.replace(/[۰-۹]/g, (d) => DIGITS.indexOf(d));

function size(bytes) {
  const units = [t`بایت`, t`کیلوبایت`, t`مگابایت`, t`گیگابایت`, t`ترابایت`];
  let unit = 0;
  while (bytes >= 1000 && unit < units.length - 1) {
    bytes /= 1024;
    unit++;
  }
  return `${number.format(bytes >= 100 ? Math.round(bytes) : bytes)} ${units[unit]}`;
}

const format = (options) => {
  const formatter = new Intl.DateTimeFormat(english ? "en-US" : "fa-IR", options);
  return (date) => formatter.format(date);
};
const weekday = format({ weekday: "long" });
const dayMonth = format({ day: "numeric", month: "long" });
const shortDate = format(english ? { dateStyle: "medium" } : { year: "numeric", month: "2-digit", day: "2-digit" });
const clock = format({ hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

/** The name of a backup is its local time, such as "2026-12-27 20:00:01". */
const timeOf = (name) => new Date(name.replace(" ", "T"));
const dayOf = (date) => t`${weekday(date)} ${dayMonth(date)}`;
const when = (date) => t`${dayOf(date)}، ساعت ${clock(date)}`;

function daysAgo(date) {
  const midnight = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
  return Math.round((midnight(new Date()) - midnight(date)) / 864e5);
}
const ago = (days) => (days <= 0 ? t`امروز` : days === 1 ? t`دیروز` : t`${number.format(days)} روز پیش`);

/** What to do about the errors a user can solve, and a button that does it; the program's own text is always shown below. */
const ERRORS = [
  [/run this command as administrator/, t`برنامه باید با دسترسی Administrator باز شود.`],
  [/Windows PE add-on/, t`محیط بازیابی این ویندوز خاموش است یا پیدا نشد. به جای آن افزونه رایگان Windows PE مایکروسافت لازم است؛ حجم آن زیاد است.`,
    [t`دریافت از مایکروسافت`, () => start({ kind: "addon" })]],
  [/already exists; choose another folder/, t`فایلی با همین نام در آن پوشه هست. پوشه دیگری انتخاب کنید؛ چیزی رونویسی نشد.`],
  [/chosen from two folders/, t`دو مورد هم‌نام از دو پوشه انتخاب شده است. هر کدام را جدا به پوشه خودش برگردانید.`],
  [/drive \w: was not found/, t`دیسک پشتیبان یا درایو پوشه‌ها وصل نیست.`],
  [/in a folder being backed up/, t`پوشه مقصد داخل یکی از همان پوشه‌هاست. جای دیگری انتخاب کنید.`],
  [/the folder .* was not found/, t`یکی از پوشه‌ها دیگر سر جایش نیست.`],
  [/takes only names/, t`وقتی چند پوشه دارید، در بخش «چه چیزی ذخیره نشود» فقط نام بنویسید، مثل node_modules یا \u2066*.tmp\u2069، نه مسیر.`],
  [/cannot leave out/, t`یکی از خط‌های «چه چیزی ذخیره نشود» درست نیست.`],
  [/on the drive being backed up/, t`پشتیبان را نمی‌شود روی همان درایو گذاشت. درایو دیگری انتخاب کنید.`],
  [/is FAT32/, t`قالب دیسک مقصد FAT32 است و فایل بزرگ نمی‌پذیرد. دیسکی با قالب NTFS یا exFAT لازم است.`],
  [/not an NTFS drive/, t`فقط درایوهای NTFS پشتیبان‌گیری می‌شوند.`],
  [/disks have changed/, t`دیسک‌ها عوض شده‌اند. فلش را دوباره انتخاب کنید.`],
  [/already exists; choose another name/, t`پشتیبان دیگری با همین نام در آن پوشه هست.`],
  [/is not connected/, t`دیسک پشتیبان وصل نیست.`],
  [/cannot move|being used by another process/, t`برنامه دیگری مشغول فایل پشتیبان است؛ شاید پشتیبان‌گیری در جریان باشد.`],
  [/copies made with another password/, t`در این فضا از قبل نسخه‌هایی با رمز دیگری هست. همان رمز را بنویسید یا جای دیگری انتخاب کنید.`],
  [/at least 8 characters/, t`رمز باید دست‌کم ۸ نویسه باشد.`],
  [/no cloud storage is connected|by another Windows user/, t`فضای ابری وصل نیست. آن را در «تنظیمات برنامه» وصل کنید.`],
  [/signing in to Google failed/, t`ورود به گوگل انجام نشد. شناسه و رمز برنامه گوگل را بررسی کنید.`],
  [/Permission denied \(|Host key verification failed/, t`سرور کلید این رایانه را نپذیرفت.`],
  [/No space|not enough space|disk full/i, t`دیسک مقصد جای خالی ندارد.`],
];

/** What to say when the backup was made and only what comes after it failed. */
const onlyAfter = (error) => /backup is good, but it was not sent/.test(error) ? t`پشتیبان گرفته شد، ولی به همه فضاهای ابری نرفت.`
  : /backup is good, but/.test(error) ? t`پشتیبان گرفته شد، ولی دستور پس از آن ناموفق بود.` : null;

let noteTimer;

/** An error with its raw text stays until it is closed; the rest leave by themselves, unless being read. */
function note(title, raw = "", action = null) {
  const box = $("note");
  const body = element("div", {}, element("strong", { textContent: title }));
  if (raw) body.append(element("pre", { textContent: raw, dir: "ltr" }));
  box.replaceChildren(body);
  if (action) box.append(element("button", { textContent: action[0], onclick: action[1] }));
  box.append(element("button", { textContent: t`بستن`, onclick: () => (box.hidden = true) }));
  box.hidden = true;
  requestAnimationFrame(() => (box.hidden = false));
  clearInterval(noteTimer);
  if (raw) return;
  noteTimer = setInterval(() => {
    if (document.hidden || box.matches(":hover, :focus-within")) return;
    clearInterval(noteTimer);
    box.hidden = true;
  }, action ? 60000 : 6000);
}

function failed(title, error) {
  const known = ERRORS.find(([pattern]) => pattern.test(error));
  note(known ? `${title} ${known[1]}` : title, String(error), known?.[2]);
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

/** Opens a menu below a button, or at the mouse. An entry is [text, action, disabled], or null for a line. */
function openMenu({ left, right, bottom }, entries) {
  const menu = $("menu");
  menu.replaceChildren(...entries.map((entry) => entry
    ? element("button", { textContent: entry[0], disabled: !!entry[2], onclick: () => {
      menu.hidePopover();
      entry[1]();
    } })
    : element("hr")));
  menu.showPopover();
  menu.style.left = `${Math.max(8, Math.min(english ? left : right - menu.offsetWidth, innerWidth - 8 - menu.offsetWidth))}px`;
  menu.style.top = `${Math.max(8, Math.min(bottom + 4, innerHeight - menu.offsetHeight - 8))}px`;
}
$("menu").onkeydown = (event) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (!step) return;
  const entries = [...$("menu").querySelectorAll("button:enabled")];
  entries.at((entries.indexOf(document.activeElement) + step) % entries.length).focus();
};

/** Asks in a dialog; `check` is the text of a check box. Answers { value, checked }, or null if it was cancelled. */
function ask({ title, text = "", ok, value = null, placeholder = "", dir = "auto", check = "", danger = false }) {
  const box = $("ask");
  const [field, tick] = box.querySelectorAll("input");
  box.querySelector("h2").textContent = title;
  box.querySelector("p").textContent = text;
  field.hidden = value == null;
  Object.assign(field, { value: value ?? "", placeholder, dir });
  tick.checked = false;
  tick.parentElement.hidden = !check;
  tick.nextElementSibling.textContent = check;
  const button = box.querySelector("[value=ok]");
  button.textContent = ok;
  button.className = danger ? "button danger" : "main";
  box.returnValue = "";
  box.showModal();
  if (danger) box.querySelector("[value='']").focus(); // so that Enter deletes nothing
  else field.select();
  return new Promise((resolve) => {
    box.onclose = () => resolve(box.returnValue ? { value: field.value.trim(), checked: tick.checked } : null);
  });
}

/* ---------- home ---------- */

async function refresh() {
  drives = await invoke("drives");
  if (plan) {
    await load(plan);
    if (!states.has(plan?.id)) return; // another one was chosen meanwhile
  }
  state = states.get(plan?.id) ?? null;
  render();
  for (const p of plans) if (p !== plan) await load(p);
  savePlans();
  renderPlans();
}

async function load(p) {
  try {
    const found = await invoke("backups", { to: p.to, id: p.id });
    if (found.backups.length) p.last = found.backups.at(-1).name;
    states.set(p.id, found);
  } catch (error) {
    states.set(p.id, { connected: true, size: 0, backups: [], runs: [], broken: true });
    if (p === plan) failed(t`فایل پشتیبان خوانده نشد.`, error);
  }
}

/** Colour, headline, detail and a short form for the list. */
function status(p, state) {
  if (!state) return ["alarm", t`هنوز پشتیبانی ندارید.`, t`یک دیسک اکسترنال وصل کنید و «پشتیبان تازه» را بزنید.`, t`راه‌اندازی نشده`];
  if (!state.connected) {
    const last = p.last ? t`آخرین پشتیبان: ${when(timeOf(p.last))}.` : "";
    return ["alarm", t`دیسک پشتیبان وصل نیست.`, t`${last} دیسک را وصل کنید تا نسخه‌ها دیده شوند.`, t`دیسک وصل نیست`];
  }
  if (state.broken) return ["alarm", t`فایل پشتیبان خوانده نمی‌شود.`, t`شاید برنامه دیگری مشغول نوشتن آن است، یا فایل خراب است.`, t`فایل خوانده نمی‌شود`];
  const newest = state.backups.at(-1);
  const failure = failureOf(state.runs.at(-1));
  if (failure) return ["alarm", onlyAfter(failure) ?? t`آخرین پشتیبان ناموفق بود.`, failure, t`آخرین اجرا ناموفق بود`];
  if (!newest) return ["alarm", t`هنوز پشتیبانی ندارید.`, p.drive ? t`اولین بار کل درایو خوانده می‌شود و چند ساعت طول می‌کشد. رایانه را روشن بگذارید.` : t`اولین بار همه پوشه‌ها خوانده می‌شوند.`, t`بدون نسخه`];
  const days = daysAgo(timeOf(newest.name));
  const missing = leftOut(state.runs.at(-1));
  const detail = missing ? t`${number.format(missing[1])} فایل خوانده نشد و در این نسخه نیست. نام آن در گزارش است.` : "";
  return days > app.late
    ? ["late", t`${number.format(days)} روز است پشتیبان نگرفته‌اید.`, detail, ago(days)]
    : ["safe", t`${ago(days)} ذخیره شد.`, detail, t`${ago(days)} ذخیره شد`];
}

const failureOf = (run) => run?.[1].match(/^FAILED: (.*)/)?.[1];

/** Number and paths of the files that could not be read in a run that was good otherwise. */
const leftOut = (run) => run?.[1].match(/^OK, .*?, left out (\d+): (.*?)(?:, sent \d+)?$/);

function numbersOf(run) {
  const numbers = run[1].match(/^OK, (\d+) s, data (\d+), added (\d+), freed (\d+)/)?.slice(1).map(Number);
  return numbers && { seconds: numbers[0], data: numbers[1], added: numbers[2], freed: numbers[3] };
}

function scheduleText(p) {
  if (!p.repeat) return t`زمان‌بندی خاموش است`;
  if (p.repeat === "event") return t`هنگام ${EVENTS.filter(([event]) => p.on.includes(event)).map(([, name]) => name).join(t` یا `)}، روزی یک بار`;
  const days = { day: t`هر روز`, month: t`روز ${number.format(p.date)} هر ماه میلادی` }[p.repeat]
    ?? DAYS.filter(([short]) => p.days.includes(short)).map(([, name]) => name).join(t`، `);
  const times = p.times.map(ownDigits).join(t` و `);
  return p.every ? t`${days} از ساعت ${times}، هر ${number.format(p.every)} ساعت` : t`${days} ساعت ${times}`;
}

function keepText(p) {
  const kept = p.keepDays ? t`${number.format(p.keep)} روز آخر می‌ماند` : t`${number.format(p.keep)} نسخه آخر می‌ماند`;
  return p.maxGb ? t`${kept}، تا سقف ${number.format(p.maxGb)} گیگابایت` : kept;
}

/** Bars of what each run added, the newest at the right. */
function spark(runs) {
  const added = runs.slice(-12).map((run) => numbersOf(run)?.added ?? 0);
  const top = Math.max(...added, 1);
  const bars = added.map((bytes, i) => {
    const height = Math.max(2, (bytes / top) * 28);
    return `<rect x="${(12 - added.length + i) * 5.2}" y="${30 - height}" width="3.6" height="${height}" rx="1.2"/>`;
  });
  return element("span", { className: "spark", innerHTML: `<svg viewBox="0 0 62 30" aria-hidden="true">${bars.join("")}</svg>` });
}

function renderPlans() {
  const ofPlan = job?.request.plan ?? job?.request.image; // not so for a rescue disk or the cloud storages
  $("plans").replaceChildren(...plans.map((p) => {
    const known = states.has(p.id);
    const [tone, , , short] = ofPlan && p === plan ? ["busy", , , job.title] : known ? status(p, states.get(p.id)) : ["", , , "…"];
    const button = element("button", { className: "plan", disabled: !!job, onclick: () => {
      usePlan(p);
      if (known) render();
      if (page === "usb") show("home");
      else show(page);
      refresh();
    } }, element("span", {}, element("strong", {}, element("bdi", { textContent: planName(p), dir: "auto" })), element("small", { textContent: short })),
      spark(states.get(p.id)?.runs ?? []));
    button.dataset.tone = tone;
    if (p === plan) button.setAttribute("aria-current", "true");
    const more = element("button", { className: "more", disabled: !!job, ariaLabel: t`کارهای ${planName(p)}`,
      onclick: () => openMenu(more.getBoundingClientRect(), planMenu(p)) }, icon("more"));
    const row = element("li", { oncontextmenu: ({ clientX, clientY }) => job || openMenu({ left: clientX, right: clientX, bottom: clientY }, planMenu(p)) }, button, more);
    row.dataset.tone = tone;
    return row;
  }));
  $("new-plan").disabled = !!job;
}

/** What a backup can do from the list. */
function planMenu(p) {
  const s = states.get(p.id);
  const away = !s?.connected || s.broken;
  const empty = away || !s.backups.length;
  const at = (name, action = () => {}) => () => {
    if (p !== plan) {
      usePlan(p);
      refresh();
    }
    render();
    show(name);
    action();
  };
  return [
    [t`بررسی سلامت`, at("home", () => start({ kind: "verify", image: s.image })), empty],
    [t`جست‌وجوی فایل‌ها`, at("browse", () => $("search").focus()), empty],
    [t`باز کردن محل فایل`, () => invoke("show_folder", { path: s.size ? s.image : p.to }), !s?.connected],
    null,
    [t`تغییر نام…`, () => renamePlan(p), away],
    [t`کپی از تنظیمات`, () => copyPlan(p)],
    [t`حذف چند نسخه…`, at("home", () => {
      marked = new Set();
      renderVersions();
    }), empty],
    [t`انتقال به جای دیگر…`, () => movePlan(p), away],
    null,
    [t`حذف…`, () => deletePlan(p)],
  ];
}

const volumeAt = (path) => (path[1] === ":" ? drives.volumes.find((v) => v.letter === path[0].toUpperCase()) : null);

/** The free space of all drives; the destination of the chosen backup is marked, also while it is away. */
function renderDisk() {
  const target = plan?.to[1] === ":" ? plan.to[0].toUpperCase() : "";
  // An empty card reader and a drive that BitLocker keeps closed have no size; discs are always full.
  const shown = drives.volumes.filter((v) => v.size && !["CDFS", "UDF"].includes(v.fs));
  if (target && !shown.some((v) => v.letter === target)) shown.push({ letter: target });
  shown.sort((a, b) => (a.letter < b.letter ? -1 : 1));
  const rows = shown.map((v) => {
    const track = element("div", { className: "track" }, element("i"));
    track.style.setProperty("--p", v.size ? (1 - v.free / v.size).toFixed(3) : 0);
    const row = element("li", { className: v.size ? "" : "away" },
      element("strong", { textContent: v.letter }), v.letter === target ? icon("layers") : element("i"),
      track, element("span", { textContent: v.size ? size(v.free) : t`وصل نیست` }));
    if (v.free < v.size / 10) row.dataset.tone = "late";
    row.title = [v.size && `\u2066${v.letter}: ${v.label}\u2069`, v.size && t`${size(v.free)} خالی از ${size(v.size)}`, v.letter === target && t`مقصد این پشتیبان`].filter(Boolean).join("\n");
    return row;
  });
  // Every 3 seconds: a new row would close the tooltip under the mouse.
  const list = $("disk").querySelector("ul");
  if (list.innerHTML === rows.map((row) => row.outerHTML).join("")) return;
  const place = list.scrollTop;
  list.replaceChildren(...rows);
  list.scrollTop = place;
}

/** Bytes that a backup reads: known for a drive, and for folders after the first backup. */
function dataSize() {
  const volume = plan.drive && drives.volumes.find((v) => v.letter === plan.source);
  return volume ? volume.size - volume.free : state?.backups?.at(-1)?.bytes;
}

function renderEnds() {
  const card = (id, picture, name, dir, details, path = "") => $(id).replaceChildren(icon(picture),
    element("span", {}, element("strong", { textContent: name, dir }), element("small", { textContent: details }),
      path ? element("small", { textContent: path, dir: "ltr" }) : ""));
  const data = dataSize();
  const bytes = data == null ? "" : t`${size(data)} داده`;
  if (plan.drive) card("end-source", "drive", t`درایو \u2066${plan.source}:\u2069`, "auto", bytes);
  else card("end-source", "dir", plan.folders.length === 1 ? plan.folders[0].split("\\").at(-1) : t`${number.format(plan.folders.length)} پوشه`, "auto", bytes, plan.folders.join(t`، `));
  const volume = volumeAt(plan.to);
  const free = volume ? t`${size(volume.free)} خالی از ${size(volume.size)}` : plan.to[1] === ":" ? t`دیسک وصل نیست` : t`پوشه شبکه`;
  card("end-target", volume || plan.to[1] === ":" ? "dir" : "net", plan.to.split("\\").filter(Boolean).at(-1), "ltr", free, plan.to);
}

/** What speaks against the destination: [kind, text]. The program refuses only the first two. */
function warningOf() {
  const target = plan && volumeAt(plan.to);
  if (!target) return null;
  if (plan.drive && target.letter === plan.source) return ["same", t`مقصد روی همان درایوی است که پشتیبانش گرفته می‌شود. پوشه‌ای روی دیسک دیگری انتخاب کنید.`];
  if (target.fs === "FAT32") return ["fat", t`قالب دیسک مقصد FAT32 است و فایل بزرگ نمی‌پذیرد. دیسکی با قالب NTFS یا exFAT لازم است.`];
  const last = state?.runs?.map(numbersOf).findLast(Boolean);
  const needed = state?.backups?.length ? last?.added : dataSize();
  if (needed > target.free) return ["space", t`شاید در مقصد جا نشود: حدود ${size(needed)} داده و ${size(target.free)} جای خالی.`];
  const sources = plan.drive ? [plan.source] : plan.folders.map((path) => path[0].toUpperCase());
  const same = target.disk != null && drives.volumes.some((v) => sources.includes(v.letter) && v.disk === target.disk);
  return same ? ["disk", t`مقصد روی همان دیسک است. اگر دیسک خراب شود، اصل و پشتیبان با هم از دست می‌روند.`] : null;
}

function renderWarning() {
  const [kind, text] = warningOf() ?? [];
  const refused = ["same", "fat"].includes(kind);
  $("warning").hidden = !kind || (kind === plan.quiet && !refused);
  $("warning").querySelector("p").textContent = text;
  $("warning").lastElementChild.hidden = refused;
  $("warning").lastElementChild.onclick = () => {
    plan.quiet = kind;
    savePlans();
    renderWarning();
  };
  return refused;
}

function render() {
  renderPlans();
  renderDisk();
  $("ends").hidden = $("timing").hidden = !plan;
  if (plan) {
    renderEnds();
    // Windows keeps the schedule itself, so the two can differ.
    const same = !state || state.broken || state.scheduled === !!plan.repeat;
    $("timing").textContent = same
      ? t`${scheduleText(plan)}؛ ${keepText(plan)}`
      : t`زمان‌بندی ویندوز با تنظیمات یکی نیست. تنظیمات را باز کنید و دوباره ذخیره کنید.`;
  }
  const [tone, headline, detail, short] = status(plan, state);
  root.dataset.state = job ? "busy" : tone;
  $("headline").textContent = headline;
  $("detail").textContent = detail;
  $("detail").hidden = !detail;
  $("detail").dir = detail && detail === failureOf(state?.runs.at(-1)) ? "ltr" : "";
  $("condition").textContent = short;
  $("app-busy").textContent = "";
  $("image").textContent = state?.image ?? "";

  const usable = state?.connected && state.backups.length > 0;
  $("backup").textContent = plan ? t`پشتیبان بگیر` : t`پشتیبان تازه`;
  const refused = renderWarning();
  $("backup").disabled = !!plan && (!state?.connected || refused);
  $("verify").hidden = $("versions-title").hidden = !usable;
  $("send").hidden = !clouds.length;
  renderFacts(usable);
  renderHistory();
  renderVersions();

  renderPage();
  $("idle").hidden = !!job;
  $("busy").hidden = !job;
  // Stopping these half-way leaves an unusable USB disk or a large temporary file.
  $("shutdown").parentElement.hidden = job?.kind !== "backup";
  $("cancel").hidden = !["backup", "verify", "extract", "move", "tools", "connect", "send", "get"].includes(job?.kind);
  renderProgress();
}

const fact = (name, value) => element("div", {}, element("dt", { textContent: name }), element("dd", { textContent: value }));

function renderFacts(usable) {
  $("facts").hidden = !usable;
  if (!usable) return;
  const newest = state.backups.at(-1);
  const date = timeOf(newest.name);
  const last = state.runs.map(numbersOf).findLast(Boolean);
  $("facts").replaceChildren(
    fact(t`آخرین نسخه`, t`${daysAgo(date) < 2 ? ago(daysAgo(date)) : dayOf(date)}، ${clock(date)}`),
    fact(t`حجم این نسخه`, size(newest.bytes)),
    fact(t`فایل پشتیبان`, size(state.size)),
    fact(t`مدت آخرین اجرا`, last ? duration(last.seconds) : "—"));
}

function renderHistory() {
  const runs = (state?.runs ?? []).slice(-30);
  $("growth").hidden = !runs.length;
  if (!runs.length) return;
  const added = runs.map((run) => numbersOf(run)?.added ?? 0);
  const top = Math.max(...added, 1);
  $("picked").textContent = "";
  $("history").replaceChildren(...runs.map((run, i) => {
    const text = t`${when(timeOf(run[0]))}، ${failureOf(run) ? t`ناموفق` : size(added[i])}`;
    const bar = element("i", { className: failureOf(run) ? "failed" : "" });
    bar.style.height = `${(added[i] / top) * 100}%`;
    const button = element("button", { ariaLabel: text, onclick: () => show("report") }, bar);
    button.onmouseenter = button.onfocus = () => ($("picked").textContent = text);
    button.onmouseleave = button.onblur = () => ($("picked").textContent = "");
    return button;
  }));
  const [from, to] = document.querySelector(".ends").children;
  from.textContent = dayMonth(timeOf(runs[0][0]));
  to.textContent = runs.length > 1 ? dayMonth(timeOf(runs.at(-1)[0])) : "";
}

function renderVersions() {
  $("versions").replaceChildren(...[...(state?.backups ?? [])].reverse().map((backup) => {
    const date = timeOf(backup.name);
    const actions = element("div");
    const showActions = () => actions.replaceChildren(
      quiet(t`دیدن فایل‌ها`, () => openVersion(backup.index)),
      quiet(t`حذف`, () => actions.replaceChildren(
        element("span", { textContent: t`برای همیشه حذف شود؟` }),
        quiet(t`حذف شود`, () => start({ kind: "delete", image: state.image, indexes: [backup.index] })),
        quiet(t`نه`, showActions))));
    const day = element("strong", { textContent: dayOf(date) });
    if (marked) {
      const tick = element("input", { type: "checkbox", checked: marked.has(backup.name), onchange: () => {
        if (tick.checked) marked.add(backup.name);
        else marked.delete(backup.name);
        renderMarked();
      } });
      day.replaceChildren(element("label", {}, tick, day.textContent));
    } else showActions();
    return element("li", {}, day, element("span", { textContent: clock(date) }), element("span", { textContent: size(backup.bytes) }), actions);
  }));
  renderMarked();
}

function renderMarked() {
  $("marked").hidden = !marked;
  $("compact").hidden = !!marked;
  $("marked").firstElementChild.textContent = marked?.size ? t`${number.format(marked.size)} نسخه انتخاب شده` : t`نسخه‌هایی را که نمی‌خواهید انتخاب کنید`;
  $("delete-marked").disabled = !marked?.size;
}

$("unmark").onclick = () => {
  marked = null;
  renderVersions();
};
$("delete-marked").onclick = async () => {
  const all = marked.size === state.backups.length;
  const sure = await ask({ title: t`${number.format(marked.size)} نسخه حذف شود؟`, ok: t`حذف شود`, danger: true,
    text: t`این کار برگشت ندارد.${all ? t` همه نسخه‌ها انتخاب شده‌اند و هیچ نسخه‌ای نمی‌ماند.` : ""}` });
  if (!sure) return;
  const names = marked;
  // A scheduled run may have changed the numbers of the versions meanwhile.
  await refresh();
  const indexes = state.backups.filter((backup) => names.has(backup.name)).map((backup) => backup.index);
  marked = null;
  if (indexes.length) start({ kind: "delete", image: state.image, indexes });
};

/* ---------- jobs ---------- */

const JOBS = {
  backup: [t`در حال پشتیبان‌گیری`, t`پشتیبان گرفته و سلامتش بررسی شد.`, t`پشتیبان گرفته نشد.`],
  verify: [t`در حال بررسی سلامت`, t`فایل پشتیبان سالم است.`, t`بررسی سلامت ناموفق بود.`],
  compact: [t`در حال آزاد کردن فضا`, t`فضای نسخه‌های حذف‌شده آزاد شد.`, t`فضا آزاد نشد.`],
  delete: [t`در حال حذف نسخه`, t`حذف شد. جای آن در فایل پشتیبان هنوز آزاد نشده است.`, t`نسخه حذف نشد.`],
  move: [t`در حال انتقال پشتیبان`, t`پشتیبان به جای تازه رفت.`, t`پشتیبان منتقل نشد؛ فایل و زمان‌بندی سر جای قبلی است.`],
  rename: [t`در حال تغییر نام`, t`نام پشتیبان عوض شد.`, t`نام پشتیبان عوض نشد.`],
  discard: [t`در حال حذف پشتیبان`, t`پشتیبان و فایلش حذف شد.`, t`فایل پشتیبان حذف نشد.`],
  extract: [t`در حال بازگرداندن فایل‌ها`, t`فایل‌ها بازگردانده شد.`, t`فایل‌ها بازگردانده نشد.`],
  schedule: [t`در حال ذخیره زمان‌بندی`, t`زمان‌بندی ذخیره شد.`, t`زمان‌بندی ذخیره نشد.`],
  unschedule: [t`در حال خاموش کردن زمان‌بندی`, t`زمان‌بندی خاموش شد.`, t`زمان‌بندی خاموش نشد.`],
  usb: [t`در حال ساخت فلش نجات`, t`فلش نجات آماده است. یک بار رایانه را با آن روشن کنید تا مطمئن شوید.`, t`فلش نجات ساخته نشد.`],
  addon: [t`در حال دریافت افزونه Windows PE`, t`افزونه نصب شد. حالا فلش یا فایل ISO را بسازید.`, t`افزونه نصب نشد.`],
  tools: [t`در حال دریافت ابزار ابری`, t`ابزار ابری آماده است.`, t`ابزار ابری دریافت نشد.`],
  connect: [t`در حال وصل شدن به فضای ابری`, t`فضای ابری وصل شد. در تنظیمات هر پشتیبان، ارسال به ابر را روشن کنید.`, t`فضای ابری وصل نشد.`],
  disconnect: [t`در حال قطع کردن فضای ابری`, t`فضای ابری قطع شد. نسخه‌های آن سر جایشان هستند.`, t`فضای ابری قطع نشد.`],
  send: [t`در حال ارسال به ابر`, t`نسخه ابری کامل است.`, t`به ابر فرستاده نشد.`],
  get: [t`در حال دریافت از ابر`, t`فایل پشتیبان دریافت شد.`, t`فایل پشتیبان دریافت نشد. اگر دوباره همین پوشه را انتخاب کنید، از همان‌جا ادامه می‌دهد.`],
  forget: [t`در حال حذف نسخه ابری`, t`نسخه ابری حذف شد.`, t`نسخه ابری حذف نشد.`],
  iso: [t`در حال ساخت فایل ISO نجات`, t`فایل ISO آماده است. یک بار با آن رایانه یا ماشین مجازی را روشن کنید تا مطمئن شوید.`, t`فایل ISO ساخته نشد.`],
};

/** Options of `cloud connect` with their labels, what an empty field shows and whether it may stay empty; and the secrets. */
const STORAGES = {
  s3: { name: t`فضای S3`, secrets: ["Secret Key"],
    options: [["endpoint", t`آدرس`, "https://s3.example.com"], ["bucket", t`نام باکت`], ["key-id", "Access Key"]],
    hint: t`برای آروان، آمازون و هر فضای سازگار با S3. باکت را از پیش بسازید و خصوصی نگه دارید.` },
  sftp: { name: t`سرور خودم (SFTP)`, secrets: [],
    options: [["host", t`آدرس سرور`], ["user", t`نام کاربری`], ["port", t`پورت`, "22", true], ["folder", t`پوشه`, "AWBack", true], ["key", t`فایل کلید خصوصی`, t`اختیاری`, true]],
    hint: t`سرور باید این رایانه را با کلید SSH و بدون رمز بپذیرد.` },
  google: { name: "Google Drive", secrets: ["Client Secret"], options: [["client-id", "Client ID"]],
    hint: t`در Google Cloud Console یک برنامه از نوع Desktop app بسازید، Google Drive API را روشن کنید و برنامه را Publish کنید؛ وگرنه ورود پس از هفت روز باطل می‌شود. پس از زدن «وصل کن» مرورگر برای ورود باز می‌شود. AWBack فقط فایل‌های خودش را می‌بیند.` },
};

/** What the program prints, the name of the step, and the title if the job is no longer what it began as. */
const PHASES = [
  [/^Scanning/, t`فهرست کردن فایل‌ها`],
  [/^Archiving/, t`ذخیره فایل‌ها`],
  [/^Verifying/, t`بررسی سلامت`],
  [/^Copying file data/, t`کپی فایل پشتیبان`],
  [/^Extracting/, t`بیرون آوردن فایل‌ها`],
  [/^Formatting the USB/, t`پاک کردن فلش`],
  [/^Copying WinPE/, t`کپی فایل‌های راه‌انداز`],
  [/^Adding BitLocker/, t`افزودن BitLocker`],
  [/^Copying the boot image/, t`کپی سیستم نجات`],
  [/^Writing the ISO/, t`نوشتن فایل ISO`],
  [/^Installing the WinPE/, t`در پنجره مایکروسافت که باز شد، نصب را تا پایان ادامه دهید`],
  ...Object.entries(STORAGES).map(([kind, { name }]) => [new RegExp(`^Sending to ${kind}`), t`ارسال به ${name}`, JOBS.send[0]]),
  [/^Removing old copies/, t`پاک کردن نسخه‌های قدیمی از ابر`, JOBS.send[0]],
  [/^Downloading from the cloud/, t`دریافت از ابر`],
  [/^Sign in to Google/, t`در مرورگری که باز شد، وارد حساب گوگل شوید`],
];
/** Jobs of the rescue page, which shows their progress itself, and their steps. */
const RESCUE = {
  usb: [t`پاک کردن فلش`, t`کپی فایل‌های راه‌انداز`, t`افزودن BitLocker`, t`کپی سیستم نجات`],
  iso: [t`کپی فایل‌های راه‌انداز`, t`افزودن BitLocker`, t`کپی سیستم نجات`, t`نوشتن فایل ISO`],
};
const UNITS = { bytes: t`بایت`, KiB: t`کیلوبایت`, MiB: t`مگابایت`, GiB: t`گیگابایت`, TiB: t`ترابایت` };
const bytesIn = (amount, unit) => amount * 1024 ** Object.keys(UNITS).indexOf(unit);

/** `after` runs if the job succeeds; `kind` names its texts in JOBS. */
async function start(request, after, kind = request.kind) {
  if (job) return note(t`یک کار دیگر هنوز در حال انجام است.`);
  $("note").hidden = true;
  $("shutdown").checked = false;
  job = { kind, request, after, title: JOBS[kind][0], started: Date.now(), text: "", phase: "", percent: null, samples: [] };
  render();
  try {
    await invoke("start", { job: request });
  } catch (error) {
    job = null;
    render();
    failed(JOBS[kind][2], error);
  }
}

listen("job", ({ payload: line }) => {
  if (!job) return;
  const [, phase, title = JOBS[job.kind][0]] = PHASES.find(([pattern]) => pattern.test(line)) ?? [];
  if (phase && phase !== job.phase) {
    Object.assign(job, { phase, title, text: "", percent: null, since: Date.now(), samples: [] });
    renderPlans();
  }
  const progress = line.match(/([\d.]+) (\w+) of ([\d.]+) (\w+) \((\d+)%\)/);
  const scanned = line.match(/([\d.]+) (\w+) scanned \((\d+) files/);
  const steps = line.match(/ steps \((\d+)%\)/);
  if (progress) {
    const [, done, doneUnit, total, totalUnit, percent] = progress;
    job.percent = Number(percent);
    // In whole gigabytes, nothing would change for minutes at the start of a large backup.
    job.text = done === "0" && doneUnit === "GiB" ? t`کمتر از ۱ گیگابایت از ${number.format(total)} ${UNITS[totalUnit]}`
      : t`${number.format(done)}${doneUnit === totalUnit ? "" : ` ${UNITS[doneUnit]}`} از ${number.format(total)} ${UNITS[totalUnit]}`;
    sample(bytesIn(Number(done), doneUnit));
  } else if (scanned) {
    job.text = t`${number.format(scanned[3])} فایل، ${ownDigits(scanned[1])} ${UNITS[scanned[2]]}`;
  } else if (steps) job.percent = Number(steps[1]);
  renderProgress();
});

/** wimlib counts in whole gigabytes when there is much to do, so a speed covers at least five seconds. */
function sample(done) {
  const { samples } = job;
  const last = samples.at(-1);
  const at = Date.now();
  if (last && (done <= last.done || at - last.at < 1000)) return;
  const from = samples.findLast((s) => at - s.at >= 5000) ?? samples[0];
  samples.push({ at, done, speed: from ? ((done - from.done) / (at - from.at)) * 1000 : 0 });
}

function remaining() {
  const seconds = (Date.now() - job.since) / 1000;
  if (!(seconds >= 20 && job.percent >= 2)) return job.kind === "connect" ? "—" : t`در حال محاسبه…`; // a sign-in has no end to foresee
  const minutes = Math.ceil((seconds * (100 - job.percent)) / job.percent / 60);
  return minutes < 60 ? t`${number.format(minutes)} دقیقه` : t`${number.format(Math.round(minutes / 6) / 10)} ساعت`;
}

/** What is being done, since when, for how long, and how much longer; it moves on while the program prints nothing. */
function renderTime() {
  if (!job) return;
  const seconds = Math.floor((Date.now() - job.started) / 1000);
  const parts = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60].map((n) => String(n).padStart(2, "0"));
  const time = t`شروع ${clock(job.started)}، زمان گذشته ${ownDigits(parts.join(":"))}، زمان مانده ${remaining()}`;
  $("job-time").textContent = job.phase ? `${job.phase} · ${time}` : time;
}
setInterval(renderTime, 1000);

function renderProgress() {
  if (!job) return;
  renderTime();
  const known = job.percent != null;
  $("condition").textContent = $("app-busy").textContent = known ? t`${job.title}، ${number.format(job.percent)}٪` : job.title;
  $("job-title").textContent = job.title;
  $("percent").hidden = document.querySelector(".now dl").hidden = !known;
  $("percent").firstElementChild.textContent = number.format(job.percent ?? 0);
  $("amount").textContent = job.text || job.phase;
  $("progress").classList.toggle("waiting", !known);
  $("progress").style.setProperty("--p", (job.percent ?? 0) / 100);

  const sending = (kinds) => kinds.map((kind) => t`ارسال به ${STORAGES[kind].name}`);
  const steps = job.kind === "backup" ? [...PHASES.slice(0, job.request.plan.verify ? 3 : 2).map(([, name]) => name), ...sending(job.request.plan.cloud)]
    : job.kind === "send" ? sending(job.request.clouds)
    : job.kind === "move" && job.phase ? [t`کپی فایل پشتیبان`, t`بررسی سلامت`] : RESCUE[job.kind] ?? [];
  if (steps.includes(job.phase)) job.step = steps.indexOf(job.phase); // tidying the cloud is part of the step before it
  $("steps").replaceChildren(...steps.map((name, i) => element("li", { textContent: name, className: i < job.step ? "done" : i === job.step ? "active" : "" })));
  renderSpeed();
}

function renderSpeed() {
  const samples = job.samples.slice(1);
  $("speed").hidden = samples.length < 2;
  $("rate").textContent = samples.length ? t`${size(samples.at(-1).speed)} در ثانیه` : "—";
  if (samples.length < 2) return;
  const [first, last] = [samples[0], samples.at(-1)];
  const span = Math.max(last.at - first.at, 60_000);
  const most = Math.max(...samples.map((s) => s.speed));
  const top = most * 1.15;
  const unit = 2 ** 20 * 10 ** Math.floor(Math.log10(top / 2 / 2 ** 20));
  const gap = [5, 2, 1].find((n) => n * unit <= top / 2) * unit;
  const lines = Array.from({ length: Math.floor(top / gap) }, (_, i) => (i + 1) * gap);
  const y = (speed) => (200 - (speed / top) * 200).toFixed(1);
  const points = samples.map((s) => `${(((s.at - first.at) / span) * 1000).toFixed(1)} ${y(s.speed)}`);
  const end = points.at(-1).split(" ")[0];
  const [text, chart] = [$("speed").querySelector("span"), $("speed").querySelector(".chart")];
  text.textContent = t`میانگین ${size(((last.done - job.samples[0].done) / (last.at - job.samples[0].at)) * 1000)}، بیشترین ${size(most)} در ثانیه`;
  chart.innerHTML = `<svg viewBox="0 0 1000 200" preserveAspectRatio="none" aria-hidden="true">
    ${lines.map((line) => `<path class="grid" d="M0 ${y(line)}H1000"/>`).join("")}
    <path class="area" d="M${points.join("L")}L${end} 200L0 200Z"/><path class="line" d="M${points.join("L")}"/></svg>`;
  for (const line of lines) {
    const label = element("span", { textContent: size(line), dir: "auto" });
    label.style.top = `${y(line) / 2}%`;
    chart.append(label);
  }
}

listen("job-end", async ({ payload: [ok, output] }) => {
  const { kind, request, after, cancelled, title } = job;
  const failure = onlyAfter(output) ?? JOBS[kind][2];
  const success = kind === "backup" && !request.plan.verify ? t`پشتیبان گرفته شد.` : JOBS[kind][1];
  job = null;
  if (ok) after?.();
  if (cancelled && kind === "backup" && title === JOBS.send[0]) note(t`ارسال به ابر لغو شد. پشتیبان تازه گرفته شده و سر جایش است.`);
  else if (cancelled) note(t`کار لغو شد. نسخه‌های قبلی دست نخورده‌اند.`);
  else if (!ok) failed(failure, output);
  else if (["extract", "get"].includes(kind)) {
    choose(null);
    note(JOBS[kind][1], "", [t`باز کردن پوشه`, () => invoke("show_folder", { path: request.to })]);
  } else if (kind === "delete") note(JOBS[kind][1], "", [t`آزاد کردن فضا`, () => start({ kind: "compact", image: request.image })]);
  else note(success);
  if ($("shutdown").checked && !cancelled) {
    invoke("shutdown", { on: true });
    note(t`${ok ? success : failure} رایانه یک دقیقه دیگر خاموش می‌شود.`, "", [t`خاموش نشود`, () => {
      invoke("shutdown", { on: false });
      $("note").hidden = true;
    }]);
  }
  $("shutdown").checked = false;
  await refresh();
  show(page);
});

// Days may have passed next to the clock.
listen("shown", () => job || refresh());
listen("close-refused", () => note(t`کار هنوز تمام نشده است. پنجره را کوچک کنید، یا اول کار را لغو کنید.`));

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
  $("chosen").firstElementChild.textContent = t`${number.format(chosen.size)} مورد انتخاب شد`;
}

async function renderFiles() {
  const box = $("files");
  const backups = state?.backups ?? [];
  const usable = backups.length > 0 && !job;
  $("version").parentElement.hidden = $("crumbs").hidden = !usable;
  if (!usable) {
    $("chosen").hidden = true;
    box.replaceChildren(element("p", { className: "empty", textContent: job ? t`تا پایان کار جاری، نسخه‌ها باز نمی‌شوند.` : t`هنوز نسخه‌ای برای دیدن نیست. اول از صفحه خانه پشتیبان بگیرید.` }));
    return;
  }
  if (!backups.some((b) => b.index === version)) version = backups.at(-1).index;
  $("version").replaceChildren(...[...backups].reverse().map((b) => new Option(when(timeOf(b.name)), b.index)));
  $("version").value = version;

  const search = $("search").value.trim();
  renderCrumbs(search);
  const mine = ++request;
  const waiting = setTimeout(() => box.replaceChildren(element("p", { className: "empty", textContent: t`در حال خواندن فهرست فایل‌ها…` })), 250);
  try {
    const files = await invoke("files", { image: state.image, index: version, folder, search });
    if (mine !== request) return;
    const rows = files.map((file) => fileRow(file, !!search));
    if (!rows.length) rows.push(element("p", { className: "empty", textContent: search ? t`فایلی با این نام پیدا نشد.` : t`این پوشه خالی است.` }));
    if (search && files.length === 500) rows.push(element("p", { className: "empty", textContent: t`۵۰۰ مورد اول نشان داده شد. نام دقیق‌تری بنویسید.` }));
    box.replaceChildren(...rows);
    box.scrollTop = 0;
  } catch (error) {
    if (mine === request) box.replaceChildren();
    failed(t`فهرست فایل‌ها خوانده نشد.`, error);
  } finally {
    clearTimeout(waiting);
  }
}

function renderCrumbs(search) {
  if (search) return $("crumbs").replaceChildren(element("button", { textContent: t`پایان جست‌وجو`, onclick: () => goTo("\\") }));
  const parts = folder.split("\\").filter(Boolean);
  const crumbs = [element("button", { textContent: planName(plan), dir: "auto", onclick: () => goTo("\\") })];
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
  const check = element("input", { type: "checkbox", checked: chosen.has(file.path), ariaLabel: t`انتخاب ${name}` });
  check.onchange = () => choose(file.path, check.checked);
  const label = element("button", { className: "name", title: name },
    element("bdi", { textContent: name, dir: "ltr" })); // as Explorer shows it
  if (withFolder) label.append(element("small", { textContent: file.path.slice(0, cut) || "\\", dir: "ltr" }));
  label.onclick = () => (file.dir ? goTo(file.path) : check.click());
  return element("div", { className: file.dir ? "file dir" : "file" }, check, icon(file.dir ? "dir" : "file"), label,
    element("span", { textContent: file.dir ? "" : size(file.size) }),
    element("span", { textContent: shortDate(new Date(file.modified * 1000)) }));
}

/* ---------- report ---------- */

function renderReport() {
  const rows = [...(state?.runs ?? [])].reverse().map((run) => {
    const failure = failureOf(run);
    const row = element("div", { className: failure ? "run failed" : "run" },
      element("strong", { textContent: t`${failure ? t`ناموفق` : t`انجام شد`}، ${when(timeOf(run[0]))}` }));
    if (failure) row.append(element("p", { textContent: failure, dir: "ltr" }));
    const numbers = numbersOf(run);
    if (numbers) {
      row.append(element("dl", {}, fact(t`به فایل اضافه شد`, size(numbers.added)), fact(t`حجم این نسخه`, size(numbers.data)),
        fact(t`مدت`, duration(numbers.seconds)), fact(t`فضای آزادشده`, numbers.freed ? size(numbers.freed) : "—")));
    }
    const missing = leftOut(run);
    if (missing) row.append(element("p", { textContent: t`${number.format(missing[1])} فایل خوانده نشد و در این نسخه نیست:` }), element("p", { textContent: missing[2], dir: "ltr" }));
    return row;
  });
  if (!rows.length) rows.push(element("p", { className: "empty", textContent: t`هنوز اجرایی ثبت نشده است.` }));
  $("runs").replaceChildren(...rows);
}

function duration(seconds) {
  if (seconds < 60) return t`${number.format(seconds)} ثانیه`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return t`${number.format(minutes)} دقیقه`;
  return t`${number.format(Math.floor(minutes / 60))} ساعت و ${number.format(minutes % 60)} دقیقه`;
}

/* ---------- settings ---------- */

/** What is being edited; `plan` changes only when it is saved. */
let draft = JSON.parse(sessionStorage.draft ?? "null"); // left by a change of the language

const options = (select, pairs, value) => {
  select.replaceChildren(...pairs.map(([v, text]) => new Option(text, v)));
  select.value = value;
};

/** Buttons of which one, or any number, can be on. */
function choices(box, type, pairs, isOn, onchange, redraw = renderSettings) {
  box.replaceChildren(...pairs.map(([value, text]) => {
    const input = element("input", { type, name: box.id || "kind", checked: isOn(value) });
    input.onchange = () => {
      onchange(value, input.checked);
      redraw();
    };
    return element("label", { className: "choice" }, input, element("span", { textContent: text }));
  }));
}

function renderSettings() {
  draft ??= structuredClone(plan);
  const ofFolders = !draft.drive;
  document.querySelector("#settings h1").textContent = draft.isNew ? t`پشتیبان تازه` : t`تنظیمات ${draft.id === draft.source ? t`درایو ` : ""}${planName(draft)}`;

  // The image file and the task are named after it, so it stays once it is saved.
  const kind = document.querySelector("#set-kind .choices");
  kind.hidden = !draft.isNew;
  choices(kind, "radio", [["folders", t`چند پوشه`], ["drive", t`کل یک درایو`]], (value) => ofFolders === (value === "folders"), (value) => changeSource(() => {
    const { drive, source, folders, keep, keepDays, compact } = structuredClone(value === "drive" ? DRIVE_PLAN : FOLDER_PLAN);
    Object.assign(draft, { drive, source: source && (driveLetters()[0] ?? source), folders, keep, keepDays, compact });
  }));
  $("set-drive").hidden = ofFolders || !draft.isNew;
  options($("set-drive").lastElementChild, driveLetters().map((letter) => [letter, `${letter}:`]), draft.source);
  $("set-folders").hidden = !ofFolders;
  $("set-kind").hidden = !ofFolders && !draft.isNew;
  $("set-name").parentElement.hidden = !draft.isNew;
  $("set-name").value = draft.id;
  $("set-name").placeholder = ofFolders ? t`مثلاً MySource` : t`اختیاری؛ وگرنه ${draft.source}`;
  $("folders").replaceChildren(...draft.folders.map((path, i) => element("li", {}, icon("dir"), element("bdi", { textContent: path, dir: "ltr" }),
    quiet(t`برداشتن`, () => {
      draft.folders.splice(i, 1);
      renderSettings();
    }))));

  $("set-to").firstElementChild.textContent = draft.to || t`انتخاب پوشه…`;
  $("set-to").firstElementChild.dir = draft.to ? "ltr" : "";
  const kinds = Object.keys(STORAGES).filter((each) => draft.cloud.includes(each) || clouds.some((c) => c.kind === each));
  choices($("set-cloud"), "checkbox", kinds.map((each) => [each, STORAGES[each].name]), (each) => draft.cloud.includes(each), (each, on) => {
    draft.cloud = kinds.filter((k) => (k === each ? on : draft.cloud.includes(k)));
    if (on) draft.compact = false; // or most of the file would be sent again each time
  });
  $("cloud-hint").textContent = !clouds.length ? t`اول فضای ابری را در «تنظیمات برنامه» وصل کنید.`
    : draft.cloud.length && draft.compact ? t`آزاد کردن فضا پس از هر پشتیبان، بخش بزرگی از فایل را عوض می‌کند و هر بار دوباره به ابر می‌رود. بهتر است آن گزینه خاموش بماند.` : "";

  choices($("set-repeat"), "radio", [["", t`خاموش`], ["day", t`هر روز`], ["week", t`روزهای هفته`], ["month", t`ماهی یک روز`], ["event", t`با رویداد`]],
    (value) => draft.repeat === value, (value) => {
      draft.repeat = value;
      draft.date = value === "month" ? 1 : null;
      if (value !== "week") draft.days = [];
      draft.on = value === "event" ? ["connect"] : [];
    });
  const byEvent = draft.repeat === "event";
  $("set-events").hidden = !byEvent;
  choices($("set-events"), "checkbox", EVENTS, (event) => draft.on.includes(event), (event, on) => {
    draft.on = on ? [...draft.on, event] : draft.on.filter((e) => e !== event);
  });
  $("set-pace").parentElement.hidden = $("set-wake").parentElement.hidden = byEvent;
  $("when-hint").textContent = byEvent
    ? t`روزی یک پشتیبان گرفته می‌شود. اگر دیسک پشتیبان وصل نباشد کاری انجام نمی‌شود و پیامی هم نمی‌آید.`
    : t`پشتیبان وقتی گرفته می‌شود که وارد ویندوز شده باشید. اگر رایانه سر ساعت خاموش باشد، پس از روشن شدن انجام می‌شود.`;
  $("set-when").hidden = !draft.repeat;
  $("set-days").hidden = draft.repeat !== "week";
  choices($("set-days"), "checkbox", DAYS, (day) => draft.days.includes(day), (day, on) => {
    draft.days = on ? [...draft.days, day] : draft.days.filter((d) => d !== day);
  });
  $("set-date").hidden = draft.repeat !== "month";
  options($("set-date").firstElementChild, Array.from({ length: 28 }, (_, i) => [i + 1, number.format(i + 1)]), draft.date ?? 1);
  options($("set-pace"), [["1", t`یک بار`], ["2", t`دو بار`], ...[1, 2, 3, 4, 6, 8, 12].map((n) => [`every ${n}`, t`هر ${number.format(n)} ساعت، از`])],
    draft.every ? `every ${draft.every}` : String(draft.times.length));
  $("time-1").value = draft.times[0];
  $("time-2").parentElement.hidden = draft.times.length < 2;
  $("time-2").value = draft.times[1] ?? "";
  $("set-wake").checked = draft.wake;

  options($("set-keep"), [1, 2, 3, 4, 5, 7, 10, 14, 30, 60, 90].map((n) => [n, number.format(n)]), draft.keep);
  $("set-unit").value = draft.keepDays ? "1" : "";
  $("set-first").checked = !!draft.keepFirst;
  $("set-max").value = draft.maxGb ?? "";
  $("set-compact").checked = draft.compact;
  $("set-verify").checked = draft.verify;

  options($("set-retry"), [0, 1, 2, 3, 5, 10].map((n) => [n, n ? t`${number.format(n)} بار دیگر تلاش کن` : t`دوباره تلاش نکن`]), draft.retry);
  options($("set-retry-wait"), [1, 5, 15, 30, 60].map((n) => [n, t`${number.format(n)} دقیقه`]), draft.retryWait);
  $("set-retry-wait").parentElement.hidden = !draft.retry;
  $("set-shutdown").checked = draft.shutdown;
  options($("set-compression"), [["none", t`بدون فشرده‌سازی`], ["fast", t`کم و سریع`], ["normal", t`معمولی`], ["high", t`زیاد و خیلی کند`]], draft.compression);
  $("set-compression").disabled = !draft.isNew && draft.to === plan.to && state?.size > 0;
  $("set-low").checked = draft.lowPriority;

  $("set-exclude").replaceChildren(...(ofFolders ? [] : ALWAYS_OUT).map((name) => element("option", { textContent: name, disabled: true })),
    ...draft.exclude.map((pattern) => element("option", { textContent: pattern, value: pattern })));
  $("exclude-remove").disabled = true;
  $("suggest").hidden = suggested().every((pattern) => draft.exclude.includes(pattern));
  document.querySelector("#suggest").parentElement.nextElementSibling.textContent = !ofFolders
    ? t`ردیف‌های کم‌رنگ هیچ‌وقت ذخیره نمی‌شوند.`
    : draft.folders.length > 1 ? t`وقتی چند پوشه دارید فقط نام یا الگو می‌شود نوشت، نه مسیر.` : "";
  $("set-before").value = draft.before;
  $("set-after").value = draft.after;
  $("remove-plan").hidden = !!draft.isNew;
  $("save-plan").disabled = $("remove-plan").disabled = !!job;
}

const driveLetters = () => drives.volumes.filter((v) => v.fs === "NTFS").map((v) => v.letter);

/** Left out of every drive by the program itself. */
const ALWAYS_OUT = ["pagefile.sys", "hiberfil.sys", "swapfile.sys", "$RECYCLE.BIN", "System Volume Information", "Windows\\CSC"];

/** What a new backup leaves out until the user says otherwise: only what nobody would miss. */
function automatic(p) {
  if (!p.drive) return ["*.tmp", "~$*", "Thumbs.db"];
  const local = `${p.source}:\\Users\\*\\AppData\\Local`;
  return ["*.tmp", "*.~", "*.tib", "*.tibx", `${local}\\Temp\\*`, `${local}\\Microsoft\\Windows\\INetCache\\*`, `${local}\\Google\\Chrome\\User Data\\*\\Cache`,
    `${local}\\Microsoft\\Edge\\User Data\\*\\Cache`, `${local}\\Mozilla\\Firefox\\Profiles\\*\\cache2`, `${local}\\Opera Software\\*\\*Cache`];
}

const suggested = () => (draft.drive ? automatic(draft) : [...automatic(draft), "desktop.ini", "node_modules", "__pycache__"]);

/** Changes what a new backup is of; the automatic part of what is left out follows. */
function changeSource(change) {
  const old = automatic(draft);
  change();
  const own = draft.exclude.filter((pattern) => !old.includes(pattern) && (draft.drive || !pattern.includes("\\")));
  draft.exclude = [...new Set([...automatic(draft), ...own.map((pattern) => pattern.replace(/^[a-z]:/i, `${draft.source}:`))])];
}

/** The folder that paths in the list have to be in; none if there are several. */
const excludeRoot = (p) => (p.drive ? `${p.source}:` : p.folders.length === 1 ? p.folders[0].replace(/\\$/, "") : null);

/** The same rules as in the program, to refuse a wrong line at once and not at the next backup. */
function excludeProblem(p, pattern) {
  if (/["<>|]/.test(pattern) || !pattern.replace(/[*?.\\]/g, "")) return t`«${pattern}» نام یا الگوی درستی نیست.`;
  if (!pattern.includes("\\")) return pattern.includes(":") ? t`«${pattern}» نام یا الگوی درستی نیست.` : null;
  const root = excludeRoot(p);
  if (!root) return t`وقتی چند پوشه دارید، در بخش «چه چیزی ذخیره نشود» فقط نام یا الگو بنویسید، نه مسیر.`;
  const inside = /^\\[^\\]/.test(pattern) || pattern.toLowerCase().startsWith(`${root.toLowerCase()}\\`);
  return inside ? null : t`\u2068${pattern}\u2069 داخل \u2066${root}\u2069 نیست.`;
}

function leaveOut(patterns) {
  const problem = patterns.map((pattern) => excludeProblem(draft, pattern)).find(Boolean);
  if (problem) return note(problem);
  draft.exclude = [...new Set([...draft.exclude, ...patterns])];
  renderSettings();
  $("set-exclude").scrollTop = $("set-exclude").scrollHeight;
}

/** Hours and minutes in the form the program takes, or null. */
function timeIn(text) {
  const parts = latinDigits(text).trim().match(/^(\d{1,2}):(\d{2})$/);
  return parts && parts[1] < 24 && parts[2] < 60 ? `${parts[1].padStart(2, "0")}:${parts[2]}` : null;
}

/** `old` is the backup that gets a new name. */
function nameProblem(p, old = p.isNew ? null : plan) {
  if ((!p.drive || p.id !== p.source) && (p.id.length < 2 || /[<>:"/\\|?*]|\.$/.test(p.id))) return t`برای این پشتیبان یک نام ساده با دست‌کم دو حرف بنویسید.`;
  return plans.some((other) => other !== old && other.id.toLowerCase() === p.id.toLowerCase()) ? t`پشتیبانی به نام ${planName(p)} از قبل هست.` : null;
}

function problemOf(p) {
  const problem = nameProblem(p) ?? (!p.drive && !p.folders.length ? t`دست‌کم یک پوشه اضافه کنید.` : null)
    ?? p.exclude.map((pattern) => excludeProblem(p, pattern)).find(Boolean);
  if (problem) return problem;
  if (!p.to) return t`جای ذخیره پشتیبان را انتخاب کنید.`;
  if (p.maxGb != null && !(Number.isInteger(p.maxGb) && p.maxGb > 0)) return t`سقف حجم را با یک عدد مثل ۵۰ بنویسید، یا خالی بگذارید.`;
  if (p.repeat === "week" && !p.days.length) return t`دست‌کم یک روز هفته را انتخاب کنید.`;
  if (p.repeat === "event" && !p.on.length) return t`دست‌کم یک رویداد را انتخاب کنید.`;
  if (p.repeat && !p.on.length && !p.times.every(timeIn)) return t`ساعت را مثل 20:30 بنویسید.`;
  return null;
}

function savePlan() {
  draft.id ||= draft.source;
  const problem = problemOf(draft);
  if (problem) return note(problem);
  const { isNew, ...saved } = draft;
  saved.times = saved.times.map((time) => timeIn(time) ?? DRIVE_PLAN.times[0]);
  if (saved.to !== plan?.to) saved.last = "";
  const store = () => {
    if (isNew) plans.push(saved);
    else plans[plans.indexOf(plan)] = saved;
    usePlan(saved);
  };
  if (saved.repeat) return start({ kind: "schedule", plan: saved }, store);
  if (!isNew && state?.scheduled) return start({ kind: "unschedule", plan: saved }, store);
  store();
  note(t`تنظیمات ذخیره شد.`);
  refresh();
  show("home");
}

/** Starts a new backup with the settings of another one. */
function copyPlan(p) {
  let i = 2;
  while (plans.some((other) => other.id.toLowerCase() === `${p.id} ${i}`.toLowerCase())) i++;
  draft = { ...structuredClone(p), id: `${p.id} ${i}`, last: "", isNew: true };
  show("settings");
}

/** Moves the image file and the schedule of a backup to where `next` says. */
function changePlan(p, next, kind) {
  const store = () => {
    plans[plans.indexOf(p)] = next;
    states.delete(p.id);
    usePlan(next);
  };
  show("home");
  start({ kind: "move", image: states.get(p.id).image, plan: next }, store, kind);
}

async function renamePlan(p) {
  const answer = await ask({ title: t`نام تازه ${planName(p)}`, ok: t`تغییر نام`, value: p.id === p.source ? "" : p.id,
    placeholder: p.drive ? t`خالی یعنی ${p.source}` : "",
    text: t`نام فایل پشتیبان، زمان‌بندی و سابقه اجراها هم عوض می‌شود.` });
  const next = { ...p, id: answer?.value || p.source || p.id };
  if (!answer || next.id === p.id) return;
  const problem = nameProblem(next, p);
  if (problem) return note(problem);
  changePlan(p, next, "rename");
}

async function movePlan(p) {
  const to = await chooseFolder(t`جای تازه فایل پشتیبان`);
  if (to && to !== p.to) changePlan(p, { ...p, to }, "move");
}

async function deletePlan(p) {
  const s = states.get(p.id);
  const file = s?.connected && s.size > 0;
  const answer = await ask({ title: t`حذف ${planName(p)}`, ok: t`حذف`, danger: true,
    text: t`پشتیبان و زمان‌بندی‌اش از فهرست برداشته می‌شود. تا گزینه زیر را نزنید، فایل پشتیبان روی دیسک می‌ماند.`,
    check: file ? t`فایل پشتیبان (${size(s.size)}) هم حذف شود` : "" });
  if (!answer) return;
  if (answer.checked) {
    const sure = await ask({ title: t`فایل پشتیبان برای همیشه حذف شود؟`, ok: t`برای همیشه حذف شود`, danger: true,
      text: t`\u2068${s.image}\u2069 با ${number.format(s.backups.length)} نسخه پاک می‌شود. به سطل بازیافت نمی‌رود و برگشت ندارد.` });
    if (!sure) return;
  }
  const remove = () => {
    plans.splice(plans.indexOf(p), 1);
    states.delete(p.id);
    usePlan(p === plan ? plans[0] : plan);
    show("home");
  };
  if (answer.checked) return start({ kind: "discard", image: s.image }, remove);
  if (s?.scheduled) return start({ kind: "unschedule", plan: p }, remove);
  remove();
  refresh();
}

$("set-drive").lastElementChild.onchange = (event) => {
  changeSource(() => (draft.source = event.target.value));
  renderSettings();
};
$("set-name").oninput = () => (draft.id = $("set-name").value.trim());
$("add-folder").onclick = async () => {
  const added = await dialog.open({ directory: true, multiple: true, title: t`پوشه‌هایی که ذخیره می‌شوند` });
  draft.folders = [...new Set([...draft.folders, ...(added ?? [])])];
  renderSettings();
};
$("set-to").onclick = async () => {
  draft.to = (await chooseFolder(t`پوشه پشتیبان`)) ?? draft.to;
  renderSettings();
};
$("set-date").firstElementChild.onchange = (event) => (draft.date = Number(event.target.value));
$("set-pace").onchange = () => {
  const [pace, hours] = $("set-pace").value.split(" ");
  draft.every = hours ? Number(hours) : null;
  draft.times = pace === "2" ? [draft.times[0], "12:00"] : [draft.times[0]];
  renderSettings();
};
$("time-1").oninput = () => (draft.times[0] = $("time-1").value);
$("time-2").oninput = () => (draft.times[1] = $("time-2").value);
$("set-wake").onchange = () => (draft.wake = $("set-wake").checked);
$("set-keep").onchange = () => (draft.keep = Number($("set-keep").value));
$("set-unit").onchange = () => (draft.keepDays = !!$("set-unit").value);
$("set-first").onchange = () => (draft.keepFirst = $("set-first").checked);
$("set-max").oninput = () => (draft.maxGb = $("set-max").value.trim() ? Number(latinDigits($("set-max").value)) : null);
$("set-compact").onchange = () => {
  draft.compact = $("set-compact").checked;
  renderSettings();
};
$("set-verify").onchange = () => (draft.verify = $("set-verify").checked);
$("set-retry").onchange = () => {
  draft.retry = Number($("set-retry").value);
  renderSettings();
};
$("set-retry-wait").onchange = () => (draft.retryWait = Number($("set-retry-wait").value));
$("set-shutdown").onchange = () => (draft.shutdown = $("set-shutdown").checked);
$("set-compression").onchange = () => (draft.compression = $("set-compression").value);
$("set-low").onchange = () => (draft.lowPriority = $("set-low").checked);
$("set-exclude").onchange = () => ($("exclude-remove").disabled = !$("set-exclude").selectedOptions.length);
$("set-exclude").onkeydown = (event) => event.key === "Delete" && $("exclude-remove").click();
$("exclude-remove").onclick = () => {
  const gone = [...$("set-exclude").selectedOptions].map((option) => option.value);
  draft.exclude = draft.exclude.filter((pattern) => !gone.includes(pattern));
  renderSettings();
};
$("exclude-add").onclick = () => {
  const root = excludeRoot(draft);
  const pick = (directory) => async () => {
    const paths = await dialog.open({ directory, multiple: true, defaultPath: `${root}\\`, title: t`چه چیزی ذخیره نشود` });
    if (paths) leaveOut(paths);
  };
  const write = async () => {
    const answer = await ask({ title: t`چه چیزی ذخیره نشود`, ok: t`افزودن`, value: "", dir: "ltr", placeholder: "*.tmp",
      text: root ? t`یک نام یا الگو، مثل \u2066*.log\u2069 یا node_modules، یا یک مسیر.` : t`یک نام یا الگو، مثل \u2066*.log\u2069 یا node_modules.` });
    if (answer?.value) leaveOut([answer.value.replaceAll("/", "\\").replace(/(.)\\$/, "$1")]);
  };
  if (!root) return write();
  openMenu($("exclude-add").getBoundingClientRect(), [[t`پوشه…`, pick(true)], [t`فایل…`, pick(false)], [t`نام یا الگو…`, write]]);
};
$("set-before").oninput = () => (draft.before = $("set-before").value.trim());
$("set-after").oninput = () => (draft.after = $("set-after").value.trim());
$("suggest").onclick = () => {
  draft.exclude = [...new Set([...draft.exclude, ...suggested()])];
  renderSettings();
};
$("save-plan").onclick = savePlan;
$("remove-plan").onclick = () => deletePlan(plan);
$("drop-draft").onclick = () => {
  draft = null;
  show("home");
};

/* ---------- rescue USB disk ---------- */

let stick = null;

function renderSticks() {
  const holdsBackups = plans.map((p) => drives.volumes.find((v) => v.letter === p.to[0]?.toUpperCase())?.disk);
  const system = drives.volumes.find((v) => v.letter === drives.system)?.disk;
  const sticks = drives.disks.filter((d) => d.usb && d.number !== system);
  stick = sticks.find((d) => d.number === stick?.number && d.model === stick.model && d.size === stick.size) ?? null;
  const rows = sticks.map((d) => {
    const used = holdsBackups.includes(d.number);
    const volumes = drives.volumes.filter((v) => v.disk === d.number)
      .map((v) => t`${v.letter}: ${v.label} (${size(v.size - v.free)} پر)`).join(t`، `);
    const input = element("input", { type: "radio", name: "stick", disabled: used, checked: d === stick });
    input.onchange = () => {
      stick = d;
      renderErase();
    };
    return element("label", { className: "choice" }, input, element("span", {}, element("bdi", { textContent: d.model || "USB" }), t`، ${size(d.size)}`,
      element("small", { textContent: used ? t`دیسک پشتیبان شماست؛ قابل انتخاب نیست.` : volumes || t`بدون درایو` })));
  });
  if (!rows.length) rows.push(element("p", { className: "lead", textContent: t`فلشی وصل نیست. وصل کنید؛ خودش این‌جا دیده می‌شود.` }));
  $("sticks").replaceChildren(...rows);
  renderErase();
}

function renderErase() {
  $("erase").hidden = !stick || !!job;
  if (!stick) return;
  $("erase").firstElementChild.replaceChildren(t`همه فایل‌های `, element("bdi", { textContent: stick.model || "USB" }), t` (${size(stick.size)}) پاک می‌شود و برنمی‌گردد. برای ادامه بنویسید «${ERASE_WORD}».`);
  $("make-usb").disabled = $("erase-word").value.trim() !== ERASE_WORD;
}

$("erase-word").oninput = renderErase;
$("make-usb").onclick = () => {
  $("erase-word").value = "";
  start({ kind: "usb", disk: stick.number, model: stick.model, size: stick.size });
};

$("make-iso").onclick = async () => {
  const file = await dialog.save({ title: t`فایل ISO کجا ذخیره شود؟`, defaultPath: "AWBack.iso", filters: [{ name: "ISO", extensions: ["iso"] }] });
  if (file) start({ kind: "iso", file });
};

/* ---------- settings of the program ---------- */

async function renderApp() {
  $("app-lang").parentElement.disabled = !!job; // the page starts again, which would lose sight of the job
  choices($("app-lang"), "radio", [["fa", "فارسی"], ["en", "English"]], (value) => app.lang === value, async (value) => {
    try {
      await invoke("use_language", { english: value === "en" });
    } catch (error) {
      return failed(t`زبان عوض نشد.`, error);
    }
    app.lang = value;
    useApp();
    Object.assign(sessionStorage, { draft: JSON.stringify(draft), page, part: "general" });
    location.reload();
  }, renderApp);
  $("app-stay").checked = app.stay;
  choices($("app-theme"), "radio", [["", t`مثل ویندوز`], ["light", t`روشن`], ["dark", t`تیره`]], (value) => app.theme === value, (value) => {
    app.theme = value;
    useApp();
  }, renderApp);
  options($("app-zoom"), [[1, t`معمولی`], [1.1, t`بزرگ`], [1.25, t`خیلی بزرگ`]], app.zoom);
  options($("app-late"), [1, 3, 7, 14, 30].map((days) => [days, t`${number.format(days)} روز`]), app.late);
  $("app-version").textContent = t`نسخه ${await getVersion()}`;
  $("check-version").textContent = t`بررسی نسخه جدید`;
  $("check-version").onclick = checkVersion;
  $("app-logon").checked = await invoke("opens_at_logon");
  $("app-defender").checked = await invoke("defender_excluded");
}

async function checkVersion() {
  const button = $("check-version");
  button.disabled = true;
  try {
    const answer = await fetch("https://api.github.com/repos/akmfad1/AWBack/releases/latest");
    if (!answer.ok) throw new Error(`GitHub: ${answer.status}`);
    const newest = (await answer.json()).tag_name.replace("v", "");
    const own = await getVersion();
    const newer = newest.localeCompare(own, "en", { numeric: true }) > 0;
    $("app-version").textContent = newer ? t`نسخه ${newest} آماده است؛ نسخه شما ${own} است.` : t`نسخه ${own}؛ تازه‌ترین نسخه همین است.`;
    if (newer) {
      button.textContent = t`دریافت`;
      button.onclick = () => invoke("open_repository", { newest: true });
    }
  } catch (error) {
    failed(t`نسخه جدید بررسی نشد.`, error);
  }
  button.disabled = false;
}

const cloudForm = { kind: "s3" }; // what is typed so far, by label; and whether it is for changing a storage that is connected
const COPY_PASSWORD = t`رمز نسخه‌ها`;

function leaveForm() {
  for (const label of ["edit", COPY_PASSWORD, ...Object.values(STORAGES).flatMap(({ secrets }) => secrets)]) delete cloudForm[label];
}

async function renderCloud() {
  const { kind, edit } = cloudForm;
  const storage = STORAGES[kind];
  const connected = clouds.find((c) => c.kind === kind);
  const google = kind === "google";
  const ready = await invoke("cloud_tools", { google });
  const kinds = element("div", { id: "cloud-kind", className: "choices segments" });
  choices(kinds, "radio", Object.entries(STORAGES).map(([each, { name }]) => [each, clouds.some((c) => c.kind === each) ? `${name} ✓` : name]), (each) => kind === each, (each) => {
    leaveForm();
    cloudForm.kind = each;
  }, renderCloud);
  if (!ready) {
    const get = element("button", { className: "button", textContent: t`دریافت ابزار ابری`, disabled: !!job, onclick: () => start({ kind: "tools", google }, renderCloud) });
    return $("cloud").replaceChildren(kinds, element("p", { className: "hint", textContent: google
      ? t`برای این فضا اول باید ابزارش از اینترنت دریافت شود (restic و rclone، حدود ۴۶ مگابایت).`
      : t`برای این فضا اول باید ابزارش از اینترنت دریافت شود (restic، حدود ۱۴ مگابایت).` }), get);
  }
  if (connected && !edit) return renderCopies(kinds, connected);
  const field = (label, placeholder = "", secret = false) => {
    const input = element("input", { className: "field command", dir: "ltr", type: secret ? "password" : "text", placeholder: secret && connected ? t`همان قبلی` : placeholder, value: cloudForm[label] ?? "", autocomplete: "off", spellcheck: false });
    input.oninput = () => (cloudForm[label] = input.value.trim());
    return element("label", { className: "line" }, element("span", { textContent: label }), input);
  };
  const secrets = [...storage.secrets, COPY_PASSWORD];
  const connect = element("button", { className: "button", textContent: connected ? t`ذخیره` : t`وصل کن`, disabled: !!job });
  connect.onclick = () => {
    const needed = [...storage.options.filter(([, , , optional]) => !optional).map(([, label]) => label), ...(connected ? [] : secrets)];
    const missing = needed.find((label) => !cloudForm[label]);
    if (missing) return note(t`«${missing}» خالی است.`);
    const options = storage.options.filter(([, label]) => cloudForm[label]).map(([option, label]) => `--${option}=${latinDigits(cloudForm[label])}`);
    start({ kind: "connect", options: [kind, ...options], secrets: secrets.map((label) => cloudForm[label] ?? "") }, () => {
      leaveForm();
      findCloud();
    });
  };
  const cancel = quiet(t`انصراف`, () => {
    leaveForm();
    renderCloud();
  });
  $("cloud").replaceChildren(kinds, element("p", { className: "hint", textContent: storage.hint }),
    ...storage.options.map(([, label, example]) => field(label, example)), ...secrets.map((label) => field(label, "", true)),
    element("p", { className: "hint", textContent: connected ? t`جای خالی رمزها یعنی همان قبلی. رمز نسخه‌هایی که از پیش در این فضا هستند با این کار عوض نمی‌شود.`
      : t`نسخه‌ها با این رمز رمزنگاری می‌شوند. آن را جایی بیرون از این رایانه یادداشت کنید؛ اگر گم شود، هیچ‌کس نمی‌تواند نسخه ابری را باز کند.` }),
    element("div", { className: "line" }, connect, ...(connected ? [cancel] : [])));
}

async function renderCopies(kinds, { kind, place, options }) {
  const list = element("ul", { id: "copies" }, element("li", { textContent: t`در حال خواندن…` }));
  const edit = quiet(t`ویرایش…`, () => {
    for (const [option, label] of STORAGES[kind].options) cloudForm[label] = options[option];
    cloudForm.edit = true;
    renderCloud();
  });
  const disconnect = quiet(t`قطع کردن…`, async () => {
    const sure = await ask({ title: t`${STORAGES[kind].name} قطع شود؟`, ok: t`قطع شود`, danger: true,
      text: t`رمزهای آن از این رایانه پاک می‌شوند و پشتیبان‌ها دیگر به آن نمی‌روند. نسخه‌هایی که در آن هستند می‌مانند.` });
    if (sure) start({ kind: "disconnect", cloud: kind }, findCloud);
  });
  $("cloud").replaceChildren(kinds, element("p", { id: "cloud-place" }, element("bdi", { textContent: place, dir: "ltr" })), list, edit, disconnect);
  try {
    const copies = await invoke("cloud_copies", { kind });
    list.replaceChildren(...copies.reverse().map((copy) => element("li", {}, element("bdi", { textContent: copy.name, dir: "ltr" }),
      element("span", { textContent: t`${when(timeOf(copy.time))}، ${size(copy.bytes)}` }),
      quiet(t`دریافت…`, async () => {
        const to = await chooseFolder(t`فایل پشتیبان کجا گذاشته شود؟`);
        if (!to) return;
        closeApp();
        show("home");
        start({ kind: "get", id: copy.id, to, cloud: kind });
      }), quiet(t`حذف…`, async () => {
        const sure = await ask({ title: t`این نسخه ابری حذف شود؟`, ok: t`حذف شود`, danger: true,
          text: t`نسخه ${when(timeOf(copy.time))} فایل «${copy.name}» از فضای ابری پاک می‌شود و برنمی‌گردد. فایل پشتیبان روی این رایانه دست نمی‌خورد.` });
        if (sure) start({ kind: "forget", id: copy.id, cloud: kind }, findCloud);
      }))));
    if (!copies.length) list.replaceChildren(element("li", { textContent: t`هنوز نسخه‌ای در ابر نیست.` }));
  } catch (error) {
    list.replaceChildren(element("li", { textContent: t`فهرست نسخه‌های ابر خوانده نشد.` }));
    if (list.isConnected && !$("app").hidden) failed(t`فهرست نسخه‌های ابر خوانده نشد.`, error);
  }
}

async function findCloud() {
  clouds = await invoke("clouds");
  // Version 0.1.0 had one storage, and a backup went there or not.
  for (const p of plans) if (!Array.isArray(p.cloud)) p.cloud = p.cloud ? clouds.map((c) => c.kind) : [];
  savePlans();
  render();
  if (!$("app").hidden) renderCloud();
}

$("app-logon").onchange = async () => {
  try {
    await invoke("set_open_at_logon", { on: $("app-logon").checked });
  } catch (error) {
    failed(t`تنظیم ذخیره نشد.`, error);
  }
  renderApp();
};
$("app-defender").onchange = async () => {
  const box = $("app-defender");
  const on = box.checked;
  const sure = !on || await ask({ title: t`Defender این فایل‌ها را بررسی نکند؟`, ok: t`بررسی نکند`, danger: true,
    text: t`اگر فایل آلوده‌ای در پشتیبان باشد، هنگام پشتیبان‌گیری و بازیابی دیده نمی‌شود، بلکه وقتی برنامه دیگری آن را باز کند. هر وقت بخواهید همین‌جا خاموشش کنید.` });
  if (sure) {
    box.disabled = true;
    try {
      await invoke("set_defender_exclusion", { on });
    } catch (error) {
      failed(t`تنظیم ذخیره نشد.`, error);
    }
    box.disabled = false;
  }
  renderApp();
};
$("app-stay").onchange = () => {
  app.stay = $("app-stay").checked;
  useApp();
};
$("app-zoom").onchange = () => {
  app.zoom = Number($("app-zoom").value);
  useApp();
};
$("app-late").onchange = () => {
  app.late = Number($("app-late").value);
  useApp();
  render();
};

// Notices drives being connected, removed or filled, also during a job; its end reads the backups again.
setInterval(async () => {
  if (document.hidden) return;
  const now = await invoke("drives");
  const key = (d) => JSON.stringify([d.disks, d.volumes.map((v) => [v.letter, v.disk, v.fs])]);
  if (job || key(now) === key(drives)) {
    drives = now;
    renderDisk();
    if (plan) renderEnds();
    return;
  }
  await refresh();
  if (page === "usb") renderSticks();
}, 3000);

/* ---------- pages and buttons ---------- */

function renderPage() {
  const shown = page === "usb" && RESCUE[job?.kind] ? "home" : page; // where the progress is
  for (const section of document.querySelectorAll("main > section")) section.hidden = section.id !== shown;
}

function show(name) {
  page = name;
  // The rescue disk belongs to no backup, and without a backup only the way home is left.
  document.querySelector("nav").hidden = !!plan && name === "usb";
  for (const tab of document.querySelectorAll("nav > button")) tab.hidden = !plan && tab.dataset.page !== "home";
  renderPage();
  for (const button of document.querySelectorAll("[data-page]")) {
    if (button.dataset.page === name) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  renderProgress();
  if (name === "browse") renderFiles();
  if (name === "report") renderReport();
  if (name === "settings") {
    renderSettings();
    document.querySelector("#settings .scroll").scrollTop = 0;
  }
  if (name === "usb") renderSticks();
}

/** Opens the settings of the program over the window. */
function openApp(part) {
  $("app").hidden = false;
  for (const behind of document.querySelectorAll("body > :is(aside, main, footer)")) behind.inert = true;
  showPart(part);
  renderApp();
  renderCloud();
}

function closeApp() {
  $("app").hidden = true;
  for (const behind of document.querySelectorAll("body > [inert]")) behind.inert = false;
}

function showPart(name) {
  for (const button of document.querySelectorAll("[data-part]")) {
    if (button.dataset.part === name) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
    $(`part-${button.dataset.part}`).hidden = button.dataset.part !== name;
  }
}

async function chooseFolder(title) {
  return dialog.open({ directory: true, title });
}

for (const button of document.querySelectorAll("[data-page]")) button.onclick = () => show(button.dataset.page);
for (const button of document.querySelectorAll("[data-window]")) {
  button.onclick = () => tauriWindow.getCurrentWindow()[button.dataset.window]();
}
for (const button of document.querySelectorAll("[data-part]")) button.onclick = () => showPart(button.dataset.part);
$("open-repository").onclick = () => invoke("open_repository", { newest: false });
$("open-app").onclick = () => openApp("general");
$("close-app").onclick = closeApp;
$("app").onclick = ({ target }) => {
  if (target === $("app")) closeApp();
};
document.addEventListener("keydown", ({ key }) => {
  if (key === "Escape" && !$("app").hidden && !document.querySelector("dialog[open], select:open")) closeApp();
});
$("theme").onclick = () => {
  app.theme = isDark() ? "light" : "dark";
  useApp();
};
windowsIsDark.onchange = useApp;
$("new-plan").onclick = () => {
  draft = { ...structuredClone(FOLDER_PLAN), exclude: automatic(FOLDER_PLAN), isNew: true };
  show("settings");
};
$("condition").onclick = () => show("home");
$("end-source").onclick = $("end-target").onclick = () => show("settings");
$("backup").onclick = () => (plan ? start({ kind: "backup", plan }) : $("new-plan").click());
$("verify").onclick = () => start({ kind: "verify", image: state.image });
$("send").onclick = () => start({ kind: "send", image: state.image, clouds: plan.cloud });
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
  const to = await chooseFolder(t`فایل‌ها کجا گذاشته شوند؟`);
  if (to) start({ kind: "extract", image: state.image, index: version, to, paths: [...chosen] });
};
document.addEventListener("contextmenu", (event) => event.preventDefault());

useApp();
invoke("use_language", { english });
findCloud().then(() => {
  cloudForm.kind = clouds[0]?.kind ?? "s3";
  show(sessionStorage.page ?? "home");
  if (sessionStorage.part) openApp(sessionStorage.part); // the language was changed there
  refresh();
});
