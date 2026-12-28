"use strict";
const { core: { invoke }, event: { listen }, window: tauriWindow, webview, dpi, dialog } = window.__TAURI__;
const $ = (id) => document.getElementById(id);
const root = document.documentElement;

const DAYS = [["SAT", "شنبه"], ["SUN", "یکشنبه"], ["MON", "دوشنبه"], ["TUE", "سه‌شنبه"], ["WED", "چهارشنبه"], ["THU", "پنجشنبه"], ["FRI", "جمعه"]];
const EVENTS = [["connect", "وصل شدن دیسک"], ["logon", "ورود به ویندوز"], ["lock", "قفل شدن رایانه"]];
const ERASE_WORD = "پاک شود";

const DRIVE_PLAN = {
  drive: true, id: "C", folders: [], to: "", exclude: [], keep: 3, keepDays: false, keepFirst: false, maxGb: null, compact: false, verify: true,
  repeat: "", times: ["20:00"], every: null, days: [], date: null, wake: true, on: [], before: "", after: "", last: "",
};
const FOLDER_PLAN = { ...DRIVE_PLAN, drive: false, id: "", keep: 7, keepDays: true, compact: true };

// Kept between runs. `last` is the time of the newest backup, to be shown while its disk is not connected.
const plans = JSON.parse(localStorage.plans ?? "null")?.map((p) => ({ ...DRIVE_PLAN, ...p })) ?? [firstPlan()];
let plan = plans.find((p) => p.id === localStorage.plan) ?? plans[0];

/** Version 0.1.0 had one backup, of a drive. */
function firstPlan() {
  const { source = "C", to = "", keep = 3, last = "" } = JSON.parse(localStorage.settings ?? "{}");
  return { ...DRIVE_PLAN, id: source, to, keep, last };
}

// Settings of the program itself. Whether it opens at sign-in is kept by Windows, as a task.
const app = { theme: "", zoom: 1, late: 7, stay: false, ...JSON.parse(localStorage.app ?? "{}") };

function useApp() {
  localStorage.app = JSON.stringify(app);
  root.style.colorScheme = app.theme; // empty: as Windows is set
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
  localStorage.plan = plan.id;
}

function usePlan(next) {
  plan = next;
  savePlans();
  version = null;
  folder = "\\";
  choose(null);
  draft = null;
  state = states.get(plan.id) ?? null;
}

const planName = (p) => (p.drive ? `${p.id}:` : p.id);

let drives = { volumes: [], disks: [], system: "C" };
const states = new Map(); // by the id of a plan: answer of `backups`, or null if there is no destination yet
let state = null; // the one of `plan`
let job = null; // { kind, request, after, title, phase, text, percent, done, since, samples }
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
  [/drive \w: was not found/, "دیسک پشتیبان یا درایو پوشه‌ها وصل نیست."],
  [/in a folder being backed up/, "پوشه مقصد داخل یکی از همان پوشه‌هاست. جای دیگری انتخاب کنید."],
  [/the folder .* was not found/, "یکی از پوشه‌ها دیگر سر جایش نیست."],
  [/takes only names/, "وقتی چند پوشه دارید، در بخش «چه چیزی ذخیره نشود» فقط نام بنویسید، مثل node_modules یا \u2066*.tmp\u2069، نه مسیر."],
  [/cannot leave out/, "یکی از خط‌های «چه چیزی ذخیره نشود» درست نیست."],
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
  await load(plan);
  if (!states.has(plan.id)) return; // another one was chosen meanwhile
  state = states.get(plan.id);
  render();
  for (const p of plans) if (p !== plan) await load(p);
  savePlans();
  renderPlans();
}

async function load(p) {
  try {
    const found = p.to ? await invoke("backups", { to: p.to, id: p.id }) : null;
    if (found?.backups.length) p.last = found.backups.at(-1).name;
    states.set(p.id, found);
  } catch (error) {
    states.set(p.id, { connected: true, size: 0, backups: [], runs: [], broken: true });
    if (p === plan) failed("فایل پشتیبان خوانده نشد.", error);
  }
}

/** Colour, headline, detail and a short form for the list. */
function status(p, state) {
  if (!state) return ["alarm", "هنوز پشتیبانی ندارید.", "یک دیسک اکسترنال وصل کنید و پوشه‌ای روی آن انتخاب کنید.", "راه‌اندازی نشده"];
  if (!state.connected) {
    const last = p.last ? `آخرین پشتیبان: ${when(timeOf(p.last))}.` : "";
    return ["alarm", "دیسک پشتیبان وصل نیست.", `${last} دیسک را وصل کنید تا نسخه‌ها دیده شوند.`, "دیسک وصل نیست"];
  }
  if (state.broken) return ["alarm", "فایل پشتیبان خوانده نمی‌شود.", "شاید برنامه دیگری مشغول نوشتن آن است، یا فایل خراب است.", "فایل خوانده نمی‌شود"];
  const newest = state.backups.at(-1);
  const failure = failureOf(state.runs.at(-1));
  if (failure) return ["alarm", "آخرین پشتیبان ناموفق بود.", failure, "آخرین اجرا ناموفق بود"];
  if (!newest) return ["alarm", "هنوز پشتیبانی ندارید.", p.drive ? "اولین بار کل درایو خوانده می‌شود و چند ساعت طول می‌کشد. رایانه را روشن بگذارید." : "اولین بار همه پوشه‌ها خوانده می‌شوند.", "بدون نسخه"];
  const days = daysAgo(timeOf(newest.name));
  return days > app.late
    ? ["late", `${number.format(days)} روز است پشتیبان نگرفته‌اید.`, "", ago(days)]
    : ["safe", `${ago(days)} ذخیره شد.`, "", `${ago(days)} ذخیره شد`];
}

const failureOf = (run) => run?.[1].match(/^FAILED: (.*)/)?.[1];

function numbersOf(run) {
  const numbers = run[1].match(/^OK, (\d+) s, data (\d+), added (\d+), freed (\d+)/)?.slice(1).map(Number);
  return numbers && { seconds: numbers[0], data: numbers[1], added: numbers[2], freed: numbers[3] };
}

function scheduleText(p) {
  if (!p.repeat) return "زمان‌بندی خاموش است";
  if (p.repeat === "event") return `هنگام ${EVENTS.filter(([event]) => p.on.includes(event)).map(([, persian]) => persian).join(" یا ")}، روزی یک بار`;
  const days = { day: "هر روز", month: `روز ${number.format(p.date)} هر ماه میلادی` }[p.repeat]
    ?? DAYS.filter(([short]) => p.days.includes(short)).map(([, persian]) => persian).join("، ");
  const times = p.times.map(persianDigits).join(" و ");
  return p.every ? `${days} از ساعت ${times}، هر ${number.format(p.every)} ساعت` : `${days} ساعت ${times}`;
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
  $("plans").replaceChildren(...plans.map((p) => {
    const known = states.has(p.id);
    const [tone, , , short] = job && p === plan ? ["busy", , , job.title] : known ? status(p, states.get(p.id)) : ["", , , "…"];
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
    return element("li", {}, button);
  }));
  $("new-plan").disabled = !!job;
}

function renderDisk() {
  const volume = plan.to && drives.volumes.find((v) => v.letter === plan.to[0].toUpperCase() && plan.to[1] === ":");
  $("disk").hidden = !volume;
  if (!volume) return;
  const used = volume.size - volume.free;
  $("disk").querySelector("bdi").textContent = `${volume.letter}:`;
  $("disk").querySelector("strong").textContent = `${size(volume.free)} خالی`;
  $("disk").querySelector(".track").style.setProperty("--p", used / volume.size);
  const [filled, total] = $("disk").lastElementChild.children;
  filled.textContent = `${size(used)} پر`;
  total.textContent = `از ${size(volume.size)}`;
}

function renderSentence() {
  const what = plan.drive
    ? element("span", { textContent: "کل درایو " }, element("bdi", { textContent: planName(plan) }))
    : element("span", { textContent: `${number.format(plan.folders.length)} پوشه`, title: plan.folders.join("\n") });
  const sentence = $("sentence");
  sentence.hidden = !plan.to;
  sentence.replaceChildren("از ", what, " در ", element("bdi", { textContent: plan.to, title: plan.to, dir: "ltr" }),
    `، با نگه‌داشتن ${number.format(plan.keep)} ${plan.keepDays ? "روز" : "نسخه"} آخر${plan.maxGb ? ` و سقف ${number.format(plan.maxGb)} گیگابایت` : ""}`);
  // Windows keeps the schedule itself, so the two can differ.
  const same = !state || state.broken || state.scheduled === !!plan.repeat;
  $("timing").hidden = !plan.to;
  $("timing").textContent = same ? scheduleText(plan) : "زمان‌بندی ویندوز با تنظیمات یکی نیست. تنظیمات را باز کنید و دوباره ذخیره کنید.";
}

function render() {
  renderPlans();
  renderDisk();
  renderSentence();
  const [tone, headline, detail, short] = status(plan, state);
  root.dataset.state = job ? "busy" : tone;
  $("headline").textContent = headline;
  $("detail").textContent = detail;
  $("detail").hidden = !detail;
  $("detail").dir = detail && detail === failureOf(state?.runs.at(-1)) ? "ltr" : "rtl";
  $("condition").textContent = short;
  $("image").textContent = state?.image ?? "";

  const usable = state?.connected && state.backups.length > 0;
  $("backup").textContent = plan.to ? "پشتیبان بگیر" : "راه‌اندازی پشتیبان";
  $("backup").disabled = !!plan.to && !state?.connected;
  $("verify").hidden = $("versions-title").hidden = !usable;
  renderFacts(usable);
  renderHistory();
  renderVersions();

  $("idle").hidden = !!job;
  $("busy").hidden = !job;
  // Stopping these half-way leaves an unusable USB disk or a large temporary file.
  $("shutdown").parentElement.hidden = job?.kind !== "backup";
  $("cancel").hidden = !["backup", "verify", "extract"].includes(job?.kind);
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
    fact("آخرین نسخه", `${daysAgo(date) < 2 ? ago(daysAgo(date)) : `${weekday(date)} ${dayMonth(date)}`}، ${clock(date)}`),
    fact("حجم این نسخه", size(newest.bytes)),
    fact("فایل پشتیبان", size(state.size)),
    fact("مدت آخرین اجرا", last ? duration(last.seconds) : "—"));
}

function renderHistory() {
  const runs = (state?.runs ?? []).slice(-30);
  $("growth").hidden = !runs.length;
  if (!runs.length) return;
  const added = runs.map((run) => numbersOf(run)?.added ?? 0);
  const top = Math.max(...added, 1);
  $("picked").textContent = "";
  $("history").replaceChildren(...runs.map((run, i) => {
    const text = `${when(timeOf(run[0]))}، ${failureOf(run) ? "ناموفق" : size(added[i])}`;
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
      quiet("دیدن فایل‌ها", () => openVersion(backup.index)),
      quiet("حذف", () => actions.replaceChildren(
        element("span", { textContent: "برای همیشه حذف شود؟" }),
        quiet("حذف شود", () => start({ kind: "delete", image: state.image, index: backup.index })),
        quiet("نه", showActions))));
    showActions();
    return element("li", {}, element("strong", { textContent: `${weekday(date)} ${dayMonth(date)}` }), element("span", { textContent: clock(date) }),
      element("span", { textContent: size(backup.bytes) }), actions);
  }));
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
  iso: ["در حال ساخت فایل ISO نجات", "فایل ISO آماده است. یک بار با آن رایانه یا ماشین مجازی را روشن کنید تا مطمئن شوید.", "فایل ISO ساخته نشد."],
};

const PHASES = [
  [/^Scanning/, "فهرست کردن فایل‌ها"],
  [/^Archiving/, "ذخیره فایل‌ها"],
  [/^Verifying/, "بررسی سلامت"],
  [/^Extracting/, "بیرون آوردن فایل‌ها"],
  [/^Copying WinPE/, "کپی فایل‌های راه‌انداز"],
  [/^Adding BitLocker/, "افزودن BitLocker؛ چند دقیقه طول می‌کشد"],
  [/^Writing the ISO/, "نوشتن فایل ISO"],
];
const UNITS = { bytes: "بایت", KiB: "کیلوبایت", MiB: "مگابایت", GiB: "گیگابایت", TiB: "ترابایت" };
const bytesIn = (amount, unit) => amount * 1024 ** Object.keys(UNITS).indexOf(unit);

/** `after` runs if the job succeeds. */
async function start(request, after) {
  if (job) return note("یک کار دیگر هنوز در حال انجام است.");
  $("note").hidden = true;
  $("shutdown").checked = false;
  job = { kind: request.kind, request, after, title: JOBS[request.kind][0], text: "", phase: "", percent: null, samples: [] };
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
  if (phase && phase !== job.phase) Object.assign(job, { phase, text: "", percent: null, since: Date.now(), samples: [] });
  const progress = line.match(/([\d.]+) (\w+) of ([\d.]+) (\w+) \((\d+)%\)/);
  const scanned = line.match(/([\d.]+) (\w+) scanned \((\d+) files/);
  if (progress) {
    const [, done, doneUnit, total, totalUnit, percent] = progress;
    job.percent = Number(percent);
    job.text = `${persianDigits(done)}${doneUnit === totalUnit ? "" : ` ${UNITS[doneUnit]}`} از ${persianDigits(total)} ${UNITS[totalUnit]}`;
    sample(bytesIn(Number(done), doneUnit));
  } else if (scanned) {
    job.text = `${number.format(scanned[3])} فایل، ${persianDigits(scanned[1])} ${UNITS[scanned[2]]}`;
  }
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
  if (seconds < 20 || job.percent < 2) return "—";
  const minutes = Math.ceil((seconds * (100 - job.percent)) / job.percent / 60);
  return minutes < 60 ? `${number.format(minutes)} دقیقه` : `${number.format(Math.round(minutes / 6) / 10)} ساعت`;
}

function renderProgress() {
  if (!job) return;
  const known = job.percent != null;
  $("condition").textContent = known ? `${job.title}، ${number.format(job.percent)}٪` : job.title;
  $("job-title").textContent = job.title;
  $("percent").hidden = document.querySelector(".now dl").hidden = !known;
  $("percent").firstElementChild.textContent = number.format(job.percent ?? 0);
  $("amount").textContent = job.text || job.phase;
  $("progress").classList.toggle("waiting", !known);
  $("progress").style.setProperty("--p", (job.percent ?? 0) / 100);
  if (known) $("left").textContent = remaining();

  const steps = job.kind === "backup" ? PHASES.slice(0, job.request.plan.verify ? 3 : 2).map(([, name]) => name) : [];
  const step = steps.indexOf(job.phase);
  $("steps").replaceChildren(...steps.map((name, i) => element("li", { textContent: name, className: i < step ? "done" : i === step ? "active" : "" })));
  renderSpeed();
}

function renderSpeed() {
  const samples = job.samples.slice(1);
  $("speed").hidden = samples.length < 2;
  $("rate").textContent = samples.length ? `${size(samples.at(-1).speed)} در ثانیه` : "—";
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
  text.textContent = `میانگین ${size(((last.done - job.samples[0].done) / (last.at - job.samples[0].at)) * 1000)}، بیشترین ${size(most)} در ثانیه`;
  chart.innerHTML = `<svg viewBox="0 0 1000 200" preserveAspectRatio="none" aria-hidden="true">
    ${lines.map((line) => `<path class="grid" d="M0 ${y(line)}H1000"/>`).join("")}
    <path class="area" d="M${points.join("L")}L${end} 200L0 200Z"/><path class="line" d="M${points.join("L")}"/></svg>`;
  for (const line of lines) {
    const label = element("span", { textContent: size(line), dir: "rtl" });
    label.style.top = `${y(line) / 2}%`;
    chart.append(label);
  }
}

listen("job-end", async ({ payload: [ok, output] }) => {
  const { kind, request, after, cancelled } = job;
  job = null;
  if (ok) after?.();
  if (cancelled) note("کار لغو شد. نسخه‌های قبلی دست نخورده‌اند.");
  else if (!ok) failed(JOBS[kind][2], output);
  else if (kind === "extract") {
    choose(null);
    note(JOBS[kind][1], "", ["باز کردن پوشه", () => invoke("show_folder", { path: request.to })]);
  } else note(JOBS[kind][1]);
  if ($("shutdown").checked && !cancelled) {
    invoke("shutdown", { on: true });
    note(`${JOBS[kind][ok ? 1 : 2]} رایانه یک دقیقه دیگر خاموش می‌شود.`, "", ["خاموش نشود", () => {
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

/* ---------- report ---------- */

function renderReport() {
  const rows = [...(state?.runs ?? [])].reverse().map((run) => {
    const failure = failureOf(run);
    const row = element("div", { className: failure ? "run failed" : "run" },
      element("strong", { textContent: `${failure ? "ناموفق" : "انجام شد"}، ${when(timeOf(run[0]))}` }));
    if (failure) row.append(element("p", { textContent: failure, dir: "ltr" }));
    const numbers = numbersOf(run);
    if (numbers) {
      row.append(element("dl", {}, fact("به فایل اضافه شد", size(numbers.added)), fact("حجم این نسخه", size(numbers.data)),
        fact("مدت", duration(numbers.seconds)), fact("فضای آزادشده", numbers.freed ? size(numbers.freed) : "—")));
    }
    return row;
  });
  if (!rows.length) rows.push(element("p", { className: "empty", textContent: "هنوز اجرایی ثبت نشده است." }));
  $("runs").replaceChildren(...rows);
}

function duration(seconds) {
  if (seconds < 60) return `${number.format(seconds)} ثانیه`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${number.format(minutes)} دقیقه`;
  return `${number.format(Math.floor(minutes / 60))} ساعت و ${number.format(minutes % 60)} دقیقه`;
}

/* ---------- settings ---------- */

/** What is being edited; `plan` changes only when it is saved. */
let draft = null;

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
  document.querySelector("#settings h1").textContent = draft.isNew ? "پشتیبان تازه" : `تنظیمات ${ofFolders ? "" : "درایو "}${planName(draft)}`;

  // The image file and the task are named after it, so it stays once it is saved.
  const kind = document.querySelector("#set-kind .choices");
  kind.hidden = !draft.isNew;
  choices(kind, "radio", [["folders", "چند پوشه"], ["drive", "کل یک درایو"]], (value) => ofFolders === (value === "folders"), (value) => {
    const { to, exclude, repeat, times, every, days, date, wake, on, before, after } = draft;
    const base = value === "drive" ? { ...DRIVE_PLAN, id: driveLetters()[0] ?? "C" } : FOLDER_PLAN;
    draft = { ...structuredClone(base), to, exclude, repeat, times, every, days, date, wake, on, before, after, isNew: true };
  });
  $("set-drive").hidden = ofFolders || !draft.isNew;
  options($("set-drive").lastElementChild, driveLetters().map((letter) => [letter, `${letter}:`]), draft.id);
  $("set-folders").hidden = !ofFolders;
  $("set-kind").hidden = !ofFolders && !draft.isNew;
  $("set-name").parentElement.hidden = !draft.isNew;
  $("set-name").value = draft.id;
  $("folders").replaceChildren(...draft.folders.map((path, i) => element("li", {}, icon("dir"), element("bdi", { textContent: path, dir: "ltr" }),
    quiet("برداشتن", () => {
      draft.folders.splice(i, 1);
      renderSettings();
    }))));

  $("set-to").firstElementChild.textContent = draft.to || "انتخاب پوشه…";
  $("set-to").firstElementChild.dir = draft.to ? "ltr" : "rtl";

  choices($("set-repeat"), "radio", [["", "خاموش"], ["day", "هر روز"], ["week", "روزهای هفته"], ["month", "ماهی یک روز"], ["event", "با رویداد"]],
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
    ? "روزی یک پشتیبان گرفته می‌شود. اگر دیسک پشتیبان وصل نباشد کاری انجام نمی‌شود و پیامی هم نمی‌آید."
    : "پشتیبان وقتی گرفته می‌شود که وارد ویندوز شده باشید. اگر رایانه سر ساعت خاموش باشد، پس از روشن شدن انجام می‌شود.";
  $("set-when").hidden = !draft.repeat;
  $("set-days").hidden = draft.repeat !== "week";
  choices($("set-days"), "checkbox", DAYS, (day) => draft.days.includes(day), (day, on) => {
    draft.days = on ? [...draft.days, day] : draft.days.filter((d) => d !== day);
  });
  $("set-date").hidden = draft.repeat !== "month";
  options($("set-date").firstElementChild, Array.from({ length: 28 }, (_, i) => [i + 1, number.format(i + 1)]), draft.date ?? 1);
  options($("set-pace"), [["1", "یک بار"], ["2", "دو بار"], ...[1, 2, 3, 4, 6, 8, 12].map((n) => [`every ${n}`, `هر ${number.format(n)} ساعت، از`])],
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

  $("set-exclude").value = draft.exclude.join("\n");
  $("set-exclude").nextElementSibling.textContent = ofFolders
    ? "هر خط یک نام، مثل \u2066*.tmp\u2069 یا node_modules. اگر فقط یک پوشه دارید، مسیر کامل هم می‌شود نوشت."
    : "هر خط یک نام مثل \u2066*.tmp\u2069، یا یک مسیر. فایل‌های موقت خود ویندوز (pagefile، hiberfil و سطل بازیافت) هیچ‌وقت ذخیره نمی‌شوند.";
  $("set-before").value = draft.before;
  $("set-after").value = draft.after;
  $("remove-plan").hidden = !!draft.isNew;
  $("save-plan").disabled = $("remove-plan").disabled = !!job;
}

const driveLetters = () => drives.volumes.filter((v) => v.fs === "NTFS").map((v) => v.letter);

function suggested() {
  if (!draft.drive) return ["*.tmp", "~$*", "desktop.ini", "Thumbs.db", "node_modules", "__pycache__"];
  const local = `${draft.id}:\\Users\\*\\AppData\\Local`;
  return ["*.tmp", `${local}\\Temp\\*`, `${local}\\Microsoft\\Windows\\INetCache\\*`, `${local}\\Google\\Chrome\\User Data\\*\\Cache`,
    `${local}\\Microsoft\\Edge\\User Data\\*\\Cache`, `${local}\\Mozilla\\Firefox\\Profiles\\*\\cache2`];
}

/** Hours and minutes in the form the program takes, or null. */
function timeIn(text) {
  const parts = latinDigits(text).trim().match(/^(\d{1,2}):(\d{2})$/);
  return parts && parts[1] < 24 && parts[2] < 60 ? `${parts[1].padStart(2, "0")}:${parts[2]}` : null;
}

function problemOf(p) {
  if (!p.drive && (p.id.length < 2 || /[<>:"/\\|?*]|\.$/.test(p.id))) return "برای این پشتیبان یک نام ساده با دست‌کم دو حرف بنویسید.";
  if (p.isNew && plans.some((other) => other.id.toLowerCase() === p.id.toLowerCase())) return `پشتیبانی به نام ${planName(p)} از قبل هست.`;
  if (!p.drive && !p.folders.length) return "دست‌کم یک پوشه اضافه کنید.";
  if (!p.to) return "جای ذخیره پشتیبان را انتخاب کنید.";
  if (p.maxGb != null && !(Number.isInteger(p.maxGb) && p.maxGb > 0)) return "سقف حجم را با یک عدد مثل ۵۰ بنویسید، یا خالی بگذارید.";
  if (p.repeat === "week" && !p.days.length) return "دست‌کم یک روز هفته را انتخاب کنید.";
  if (p.repeat === "event" && !p.on.length) return "دست‌کم یک رویداد را انتخاب کنید.";
  if (p.repeat && !p.on.length && !p.times.every(timeIn)) return "ساعت را مثل 20:30 بنویسید.";
  return null;
}

function savePlan() {
  const problem = problemOf(draft);
  if (problem) return note(problem);
  const { isNew, ...saved } = draft;
  saved.times = saved.times.map((time) => timeIn(time) ?? DRIVE_PLAN.times[0]);
  if (saved.to !== plan.to) saved.last = "";
  const store = () => {
    if (isNew) plans.push(saved);
    else plans[plans.indexOf(plan)] = saved;
    usePlan(saved);
  };
  if (saved.repeat) return start({ kind: "schedule", plan: saved }, store);
  if (!isNew && state?.scheduled) return start({ kind: "unschedule", plan: saved }, store);
  store();
  note("تنظیمات ذخیره شد.");
  refresh();
  show("home");
}

function removePlan() {
  const removed = plan;
  const remove = () => {
    plans.splice(plans.indexOf(removed), 1);
    if (!plans.length) plans.push(structuredClone(DRIVE_PLAN));
    usePlan(plans[0]);
    show("home");
  };
  note("این پشتیبان و زمان‌بندی‌اش از فهرست برداشته شود؟ فایل پشتیبان روی دیسک می‌ماند.", "", ["برداشته شود", () => {
    $("note").hidden = true;
    if (state?.scheduled) return start({ kind: "unschedule", plan: removed }, remove);
    remove();
    refresh();
  }]);
}

$("set-drive").lastElementChild.onchange = (event) => (draft.id = event.target.value);
$("set-name").oninput = () => (draft.id = $("set-name").value.trim());
$("add-folder").onclick = async () => {
  const added = await dialog.open({ directory: true, multiple: true, title: "پوشه‌هایی که ذخیره می‌شوند" });
  draft.folders = [...new Set([...draft.folders, ...(added ?? [])])];
  renderSettings();
};
$("set-to").onclick = async () => {
  draft.to = (await chooseFolder("پوشه پشتیبان")) ?? draft.to;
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
$("set-compact").onchange = () => (draft.compact = $("set-compact").checked);
$("set-verify").onchange = () => (draft.verify = $("set-verify").checked);
$("set-exclude").oninput = () => (draft.exclude = $("set-exclude").value.split("\n").map((line) => line.trim()).filter(Boolean));
$("set-before").oninput = () => (draft.before = $("set-before").value.trim());
$("set-after").oninput = () => (draft.after = $("set-after").value.trim());
$("suggest").onclick = () => {
  draft.exclude = [...new Set([...draft.exclude, ...suggested()])];
  renderSettings();
};
$("save-plan").onclick = savePlan;
$("remove-plan").onclick = removePlan;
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

$("make-iso").onclick = async () => {
  const file = await dialog.save({ title: "فایل ISO کجا ذخیره شود؟", defaultPath: "AWBack.iso", filters: [{ name: "ISO", extensions: ["iso"] }] });
  if (file) start({ kind: "iso", file });
};

/* ---------- settings of the program ---------- */

async function renderApp() {
  $("app-stay").checked = app.stay;
  choices($("app-theme"), "radio", [["", "مثل ویندوز"], ["light", "روشن"], ["dark", "تیره"]], (value) => app.theme === value, (value) => {
    app.theme = value;
    useApp();
  }, renderApp);
  options($("app-zoom"), [[1, "معمولی"], [1.1, "بزرگ"], [1.25, "خیلی بزرگ"]], app.zoom);
  options($("app-late"), [1, 3, 7, 14, 30].map((days) => [days, `${number.format(days)} روز`]), app.late);
  $("app-logon").checked = await invoke("opens_at_logon");
}

$("app-logon").onchange = async () => {
  try {
    await invoke("set_open_at_logon", { on: $("app-logon").checked });
  } catch (error) {
    failed("تنظیم ذخیره نشد.", error);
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
  for (const button of document.querySelectorAll("[data-page]")) {
    if (button.dataset.page === name) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  renderProgress();
  if (name === "browse") renderFiles();
  if (name === "report") renderReport();
  if (name === "settings") renderSettings();
  if (name === "usb") renderSticks();
  if (name === "app") renderApp();
}

async function chooseFolder(title) {
  return dialog.open({ directory: true, title });
}

for (const button of document.querySelectorAll("[data-page]")) button.onclick = () => show(button.dataset.page);
for (const button of document.querySelectorAll("[data-window]")) {
  button.onclick = () => tauriWindow.getCurrentWindow()[button.dataset.window]();
}
$("new-plan").onclick = () => {
  draft = { ...structuredClone(FOLDER_PLAN), isNew: true };
  show("settings");
};
$("condition").onclick = () => show("home");
$("backup").onclick = () => (plan.to ? start({ kind: "backup", plan }) : show("settings"));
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

useApp();
show("home");
refresh();
