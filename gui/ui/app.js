"use strict";
const { core: { invoke }, event: { listen }, window: tauriWindow, dialog } = window.__TAURI__;
const $ = (id) => document.getElementById(id);
const root = document.documentElement;

const DAYS = [["SAT", "شنبه"], ["SUN", "یکشنبه"], ["MON", "دوشنبه"], ["TUE", "سه‌شنبه"], ["WED", "چهارشنبه"], ["THU", "پنجشنبه"], ["FRI", "جمعه"]];
const EVENTS = [["connect", "وصل شدن دیسک"], ["logon", "ورود به ویندوز"], ["lock", "قفل شدن رایانه"]];
const LATE_AFTER_DAYS = 7;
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
  state = null;
}

const planName = (p) => (p.drive ? `${p.id}:` : p.id);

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
  try {
    state = plan.to ? await invoke("backups", { to: plan.to, id: plan.id }) : null;
    if (state?.backups.length) plan.last = state.backups.at(-1).name;
    savePlans();
  } catch (error) {
    state = { connected: true, size: 0, backups: [], runs: [], broken: true };
    failed("فایل پشتیبان خوانده نشد.", error);
  }
  render();
}

/** Colour, headline and detail for the present condition. */
function status() {
  if (job) return ["busy", job.title, job.text];
  if (!state) return ["alarm", "هنوز پشتیبانی ندارید.", "یک دیسک اکسترنال وصل کنید و پوشه‌ای روی آن انتخاب کنید."];
  if (!state.connected) {
    const last = plan.last ? `آخرین پشتیبان: ${when(timeOf(plan.last))}.` : "";
    return ["alarm", "دیسک پشتیبان وصل نیست.", `${last} دیسک را وصل کنید تا نسخه‌ها دیده شوند.`];
  }
  if (state.broken) return ["alarm", "فایل پشتیبان خوانده نمی‌شود.", "شاید برنامه دیگری مشغول نوشتن آن است، یا فایل خراب است."];
  const newest = state.backups.at(-1);
  const failure = failureOf(state.runs.at(-1));
  if (failure) return ["alarm", "آخرین پشتیبان ناموفق بود.", failure];
  if (!newest) return ["alarm", "هنوز پشتیبانی ندارید.", plan.drive ? "اولین بار کل درایو خوانده می‌شود و چند ساعت طول می‌کشد. رایانه را روشن بگذارید." : "اولین بار همه پوشه‌ها خوانده می‌شوند."];
  const date = timeOf(newest.name);
  const days = daysAgo(date);
  const detail = `${when(date)}. ${number.format(state.backups.length)} نسخه در یک فایل ${size(state.size)}ی.`;
  return days > LATE_AFTER_DAYS
    ? ["late", `${number.format(days)} روز است پشتیبان نگرفته‌اید.`, detail]
    : ["safe", `${ago(days)} ذخیره شد.`, detail];
}

const failureOf = (run) => run?.[1].match(/^FAILED: (.*)/)?.[1];

function scheduleText(p) {
  if (!p.repeat) return "زمان‌بندی خاموش است";
  if (p.repeat === "event") return `هنگام ${EVENTS.filter(([event]) => p.on.includes(event)).map(([, persian]) => persian).join(" یا ")}، روزی یک بار`;
  const days = { day: "هر روز", month: `روز ${number.format(p.date)} هر ماه میلادی` }[p.repeat]
    ?? DAYS.filter(([short]) => p.days.includes(short)).map(([, persian]) => persian).join("، ");
  const times = p.times.map(persianDigits).join(" و ");
  return p.every ? `${days} از ساعت ${times}، هر ${number.format(p.every)} ساعت` : `${days} ساعت ${times}`;
}

function renderPlan() {
  $("plans").replaceChildren(
    ...plans.map((p) => {
      const button = element("button", { disabled: !!job, onclick: () => {
        usePlan(p);
        refresh();
      } }, element("bdi", { textContent: planName(p) }));
      button.setAttribute("aria-pressed", p === plan);
      return button;
    }),
    quiet("+ پشتیبان تازه", () => {
      draft = { ...structuredClone(FOLDER_PLAN), isNew: true };
      show("settings");
    }));
  const what = plan.drive
    ? element("span", { textContent: "کل درایو " }, element("bdi", { textContent: planName(plan) }))
    : element("span", { textContent: `${number.format(plan.folders.length)} پوشه`, title: plan.folders.join("\n") });
  const sentence = document.querySelector(".plan");
  sentence.hidden = !plan.to;
  sentence.replaceChildren("از ", what, " در ", element("bdi", { textContent: plan.to, title: plan.to, dir: "ltr" }),
    `، با نگه‌داشتن ${number.format(plan.keep)} ${plan.keepDays ? "روز" : "نسخه"} آخر${plan.maxGb ? ` و سقف ${number.format(plan.maxGb)} گیگابایت` : ""}`);
  // Windows keeps the schedule itself, so the two can differ.
  const same = !state || state.broken || state.scheduled === !!plan.repeat;
  $("timing").hidden = !plan.to;
  $("timing").textContent = same ? scheduleText(plan) : "زمان‌بندی ویندوز با تنظیمات یکی نیست. تنظیمات را باز کنید و دوباره ذخیره کنید.";
}

function render() {
  renderPlan();
  const [colour, headline, detail] = status();
  root.dataset.state = colour;
  $("headline").textContent = headline;
  $("detail").textContent = detail;
  $("detail").dir = !job && detail === failureOf(state?.runs.at(-1)) ? "ltr" : "rtl";
  $("idle").hidden = !!job;
  $("busy").hidden = !job;
  // Stopping these half-way leaves an unusable USB disk or a large temporary file.
  $("shutdown").parentElement.hidden = job?.kind !== "backup";
  $("cancel").hidden = !["backup", "verify", "extract"].includes(job?.kind);

  const usable = state?.connected && state.backups.length > 0;
  $("backup").textContent = plan.to ? "پشتیبان بگیر" : "راه‌اندازی پشتیبان";
  $("backup").disabled = !!plan.to && !state?.connected;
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

/** `after` runs if the job succeeds. */
async function start(request, after) {
  if (job) return note("یک کار دیگر هنوز در حال انجام است.");
  $("note").hidden = true;
  $("shutdown").checked = false;
  job = { kind: request.kind, request, after, title: JOBS[request.kind][0], text: "", phase: "", percent: null };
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
    const numbers = run[1].match(/^OK, (\d+) s, data (\d+), added (\d+), freed (\d+)/)?.slice(1).map(Number);
    if (numbers) {
      const [seconds, data, added, freed] = numbers;
      const cell = (name, value) => element("div", {}, element("dt", { textContent: name }), element("dd", { textContent: value }));
      row.append(element("dl", {}, cell("به فایل اضافه شد", size(added)), cell("حجم این نسخه", size(data)),
        cell("مدت", duration(seconds)), cell("فضای آزادشده", freed ? size(freed) : "—")));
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
function choices(box, type, pairs, isOn, onchange) {
  box.replaceChildren(...pairs.map(([value, text]) => {
    const input = element("input", { type, name: box.id || "kind", checked: isOn(value) });
    input.onchange = () => {
      onchange(value, input.checked);
      renderSettings();
    };
    return element("label", { className: "choice" }, input, element("span", { textContent: text }));
  }));
}

function renderSettings() {
  draft ??= structuredClone(plan);
  const ofFolders = !draft.drive;
  document.querySelector("#settings h2").textContent = draft.isNew ? "پشتیبان تازه" : `تنظیمات ${ofFolders ? "" : "درایو "}${planName(draft)}`;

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
  if (name === "report") renderReport();
  if (name === "settings") renderSettings();
  if (name === "usb") renderSticks();
}

async function chooseFolder(title) {
  return dialog.open({ directory: true, title });
}

for (const button of document.querySelectorAll("nav button")) button.onclick = () => show(button.dataset.page);
for (const button of document.querySelectorAll("[data-window]")) {
  button.onclick = () => tauriWindow.getCurrentWindow()[button.dataset.window]();
}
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

show("home");
refresh();
