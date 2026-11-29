// FeatherClip multi-platform mockups. Tokens, icons and component geometry come from
// native/desktop/ui/featherclip.slint. Output: mockups/png/*.png
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');
const QR = require('qrcode');

const ROOT = path.resolve(__dirname, '../..');
const ICONS = path.join(ROOT, 'native/desktop/ui/icons');
const OUT = path.join(ROOT, 'mockups/png');
const HTML_OUT = path.join(ROOT, 'mockups/mockups.html');

// Material icon paths for platform glyphs that the Linux-only source does not ship.
const EXTRA = require('../icons/extra-paths.json');
const svgCache = {};
function iconUrl(name) {
  if (svgCache[name]) return svgCache[name];
  let svg;
  if (EXTRA[name]) svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="${EXTRA[name]}"/></svg>`;
  else {
    const f = path.join(ICONS, `${name}.svg`);
    svg = fs.readFileSync(fs.existsSync(f) ? f : path.join(ICONS, 'info.svg'), 'utf8');
  }
  return (svgCache[name] = `url('data:image/svg+xml;base64,${Buffer.from(svg).toString("base64")}')`);
}
const ic = (name, color = 'var(--muted)', size = 18, extra = '') =>
  `<i class="ic" style="background:${color};width:${size}px;height:${size}px;-webkit-mask-image:${iconUrl(name)};${extra}"></i>`;
const b64 = (f) => `data:image/png;base64,${fs.readFileSync(path.join(ICONS, f)).toString('base64')}`;
const LOGO = b64('featherclip.png');
const CHECKER = b64('checkerboard.png');

const CSS = `
*{box-sizing:border-box;margin:0;padding:0}
body{font-family:"Google Sans Flex","Google Sans","Roboto",-apple-system,"Segoe UI",sans-serif;background:#d9dde3;padding:40px;color:#1f1f1f}
.light{--bg:#f8fafd;--sidebar:#f0f4f9;--surface:#fff;--sc:#e9eef6;--sh:#dde3ea;--hover:#1f1f1f0c;--outline:#c4c7c5;--os:#e1e3e1;--text:#1f1f1f;--muted:#444746;--primary:#0b57d0;--onp:#fff;--sel:#c2e7ff;--onsel:#001d35;
--blue:#1a73e8;--bluebg:#d3e3fd;--bluefg:#041e49;--green:#1e8e3e;--greenbg:#c4eed0;--greenfg:#072711;--yellow:#e37400;--yellowbg:#fef0c7;--yellowfg:#3b2500;--red:#d93025;--redbg:#fce8e6;--redfg:#410e0b;--purple:#8430ce;--purplebg:#f3e8fd;--purplefg:#2c0a4f;--scrim:#00000052}
.dark{--bg:#131314;--sidebar:#1e1f20;--surface:#1e1f20;--sc:#282a2c;--sh:#333537;--hover:#ffffff10;--outline:#444746;--os:#333537;--text:#e3e3e3;--muted:#c4c7c5;--primary:#a8c7fa;--onp:#062e6f;--sel:#004a77;--onsel:#c2e7ff;
--blue:#a8c7fa;--bluebg:#0842a0;--bluefg:#d3e3fd;--green:#6dd58c;--greenbg:#0f5223;--greenfg:#c4eed0;--yellow:#fdd663;--yellowbg:#593e00;--yellowfg:#fef0c7;--red:#f2b8b5;--redbg:#690d07;--redfg:#fce8e6;--purple:#d7aefb;--purplebg:#5b2187;--purplefg:#f3e8fd;--scrim:#00000080}
.ic{display:inline-block;flex:none;-webkit-mask-size:contain;-webkit-mask-repeat:no-repeat;-webkit-mask-position:center}
.screen{position:relative;overflow:hidden;background:var(--bg);color:var(--text)}
.sheet{display:flex;flex-wrap:wrap;gap:36px;align-items:flex-start}
.frame{display:flex;flex-direction:column;gap:12px;align-items:flex-start}
.cap{font:600 15px/1.35 -apple-system,sans-serif;color:#1f1f1f;max-width:520px}
.cap small{display:block;font-weight:400;color:#444746;font-size:13px;margin-top:3px}
h1.group{width:100%;font:700 24px -apple-system,sans-serif;color:#1f1f1f;margin-top:18px}
.row{display:flex;align-items:center}
.col{display:flex;flex-direction:column}
.grow{flex:1;min-width:0}
.ell{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
/* phone chrome */
.status{height:36px;display:flex;align-items:center;justify-content:space-between;padding:0 22px 0 24px;font-size:14px;font-weight:500;color:var(--text)}
.status .dots{display:flex;gap:6px;align-items:center}
.gesture{position:absolute;bottom:0;left:0;right:0;height:22px;display:flex;justify-content:center;align-items:center}
.gesture span{width:108px;height:4px;border-radius:2px;background:var(--text);opacity:.55}
/* components */
.iconbtn{width:40px;height:40px;border-radius:20px;display:flex;align-items:center;justify-content:center;flex:none}
.iconbtn.tonal{background:var(--sc)}
.search{height:48px;border-radius:24px;background:var(--sc);border:1px solid var(--os);display:flex;align-items:center;gap:12px;padding:0 16px;color:var(--muted);font-size:15px}
.seg{height:40px;border-radius:20px;background:var(--sc);display:flex;padding:3px;gap:2px}
.seg div{flex:1;border-radius:17px;display:flex;align-items:center;justify-content:center;gap:7px;font-size:13px;font-weight:500;color:var(--muted)}
.seg div.on{background:var(--sel);color:var(--onsel);font-weight:700}
.chip{height:32px;border-radius:16px;border:1px solid var(--os);background:var(--surface);display:flex;align-items:center;gap:6px;padding:0 12px;font-size:13px;font-weight:600;color:var(--text);flex:none}
.chip.on{background:var(--sel);border-color:transparent;color:var(--onsel)}
.section{font-size:13px;font-weight:700;color:var(--muted);height:28px;display:flex;align-items:center}
.tile{position:relative;border-radius:20px;background:var(--surface);border:1px solid var(--os);overflow:hidden;box-shadow:0 1px 2px #00000014;flex:none}
.tile.active{border:2.5px solid var(--primary);box-shadow:0 3px 12px #0b57d026}
.tile .head{height:52px;position:relative}
.tile .head .t{position:absolute;left:16px;top:8px;font-size:15.5px;font-weight:700}
.tile .head .a{position:absolute;left:16px;top:28px;font-size:12px;font-weight:500;opacity:.75}
.tile .badge{position:absolute;top:9px;width:34px;height:34px;border-radius:17px;display:flex;align-items:center;justify-content:center}
.tile .pin{position:absolute;right:10px;top:14px;width:24px;height:24px;border-radius:12px;background:var(--primary);display:flex;align-items:center;justify-content:center}
.tile .body{position:absolute;left:0;right:0;top:52px;bottom:0}
.tile .txt{position:absolute;left:14px;right:14px;top:12px;max-height:calc(100% - 46px);display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:var(--lines,6);font-size:15px;line-height:1.36;overflow:hidden;white-space:pre-wrap;word-break:break-word}
.tile .meta{position:absolute;left:14px;bottom:9px;font-size:12.5px;font-weight:500;color:var(--muted)}
.dockbadge{height:24px;border-radius:12px;background:#1f1f1fcc;color:#fff;font-size:12px;font-weight:600;padding:0 8px;display:flex;align-items:center}
.card{border-radius:22px;background:var(--surface);border:1px solid var(--os);overflow:hidden}
.srow{display:flex;align-items:center;gap:14px;padding:0 18px;position:relative}
.srow+.srow:before{content:"";position:absolute;top:0;left:18px;right:18px;height:1px;background:var(--os)}
.srow .bub{width:40px;height:40px;border-radius:20px;display:flex;align-items:center;justify-content:center;flex:none}
.srow .l{font-size:14.5px;font-weight:600}
.srow .d{font-size:12.5px;color:var(--muted);margin-top:3px}
.sw{width:48px;height:28px;border-radius:14px;position:relative;flex:none}
.sw.on{background:var(--primary)}
.sw.off{background:var(--sc);border:2px solid var(--outline)}
.sw.on>span{position:absolute;left:24px;top:4px;width:20px;height:20px;border-radius:10px;background:var(--onp);display:flex;align-items:center;justify-content:center}
.sw.off>span{position:absolute;left:5px;top:5px;width:14px;height:14px;border-radius:7px;background:var(--outline)}
.choice{height:36px;border-radius:18px;background:var(--sc);border:1px solid var(--os);display:flex;padding:3px;gap:2px;width:186px;flex:none}
.choice div{flex:1;border-radius:15px;display:flex;align-items:center;justify-content:center;font-size:12px;font-weight:500;color:var(--muted)}
.choice div.on{background:var(--sel);color:var(--onsel);font-weight:700}
.stepper{display:flex;align-items:center;gap:4px;flex:none}
.stepper b{width:32px;height:32px;border-radius:16px;background:var(--sc);color:var(--primary);display:flex;align-items:center;justify-content:center;font-size:16px}
.stepper span{width:64px;text-align:center;font-size:13px;font-weight:600}
.dev{height:82px;border-radius:22px;background:var(--surface);border:1px solid var(--os);display:flex;align-items:center;gap:14px;padding:0 18px}
.dev .av{width:46px;height:46px;border-radius:23px;display:flex;align-items:center;justify-content:center;flex:none}
.dev .n{font-size:15px;font-weight:700}
.dev .p{font-size:13px;color:var(--muted);margin-top:4px}
.tag{height:22px;border-radius:11px;padding:0 8px;font-size:11.5px;font-weight:700;display:inline-flex;align-items:center}
.pill{height:40px;border-radius:20px;padding:0 22px;display:inline-flex;align-items:center;justify-content:center;gap:8px;font-size:14px;font-weight:600}
.pill.primary{background:var(--primary);color:var(--onp)}
.pill.tonal{background:var(--sel);color:var(--onsel)}
.pill.flat{color:var(--primary)}
.nav{height:44px;border-radius:22px;display:flex;align-items:center;gap:12px;padding:0 14px 0 16px;font-size:14px;font-weight:500}
.nav.on{background:var(--sel);color:var(--onsel);font-weight:700}
.topbar{height:64px;display:flex;align-items:center;gap:6px;padding:0 8px}
.topbar .title{font-size:22px;font-weight:500;margin-left:6px}
.field{height:52px;border-radius:14px;border:1px solid var(--outline);background:var(--sc);display:flex;align-items:center;padding:0 16px;font-size:15px;color:var(--muted)}
.fab{position:absolute;width:56px;height:56px;border-radius:16px;background:var(--sel);display:flex;align-items:center;justify-content:center;box-shadow:0 3px 8px #00000030}
.sheetrow{display:flex;align-items:center;gap:18px;height:52px;padding:0 12px;font-size:15px;font-weight:600}
.menu{position:absolute;border-radius:16px;background:var(--surface);border:1px solid var(--os);box-shadow:0 6px 24px #00000033;padding:6px}
.menu .mi{height:44px;border-radius:12px;display:flex;align-items:center;gap:12px;padding:0 12px;font-size:14px;font-weight:600}
`;

// ---------- sample data (synthetic) ----------
const SCENE = `data:image/svg+xml;base64,${Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#8ec5ff"/><stop offset="1" stop-color="#fde2c4"/></linearGradient></defs><rect width="320" height="180" fill="url(#s)"/><circle cx="238" cy="58" r="22" fill="#fff6c9"/><path d="M0 130 70 72l50 40 46-34 70 52 84-46v96H0z" fill="#4f7cac"/><path d="M0 150 90 104l60 32 60-24 110 38v30H0z" fill="#2f5d50"/></svg>`).toString('base64')}`;
const LINKIMG = `data:image/svg+xml;base64,${Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 160"><rect width="320" height="160" fill="#1f2a44"/><circle cx="70" cy="80" r="46" fill="#a8c7fa"/><rect x="140" y="40" width="140" height="22" rx="11" fill="#c4eed0"/><rect x="140" y="74" width="110" height="16" rx="8" fill="#fef0c7"/><rect x="140" y="100" width="80" height="16" rx="8" fill="#fce8e6"/></svg>`).toString('base64')}`;

const ITEMS = [
  { kind: 'text', age: '3 days ago', pinned: true, detail: 'Studio wifi for guests: Feather-Guest\nPassphrase is on the fridge.', meta: '56 characters' },
  { kind: 'link', age: 'Just now', title: 'Material 3 Expressive', detail: 'm3.material.io/blog/building-with-m3-expressive', img: LINKIMG },
  { kind: 'image', age: '4 minutes ago', dims: '2560 × 1440', meta: '1.2 MB', img: SCENE },
  { kind: 'text', age: '12 minutes ago', detail: 'cargo build --release --target aarch64-linux-android', meta: '51 characters' },
  { kind: 'html', age: '1 hour ago', detail: '<section class="hero">\n  <h1>Spring launch</h1>\n  <p>Copy once, paste anywhere.</p>\n</section>', meta: '94 characters' },
  { kind: 'text', age: '2 hours ago', detail: 'Reminder: the Thursday review moved to 15:30. Bring the latency numbers from the Windows ARM build and the Fold screenshots.', meta: '122 characters' },
];
const FILE1 = { kind: 'file', age: '8 minutes ago', name: 'Fold7-review-notes.pdf', ext: 'PDF', meta: 'PDF · 4.2 MB' };
const FILE2 = { kind: 'file', age: 'Just now', name: 'studio-walkthrough.mp4', ext: 'MP4', meta: 'MP4 · 312 MB', progress: 0.62 };
const KIND = {
  text: ['Text', 'bluebg', 'bluefg', 'blue', 'text'],
  link: ['Link', 'greenbg', 'greenfg', 'green', 'link'],
  html: ['HTML', 'yellowbg', 'yellowfg', 'yellow', 'html'],
  image: ['Image', 'redbg', 'redfg', 'red', 'image'],
  file: ['File', 'purplebg', 'purplefg', 'purple', 'file'],
};

function tile(it, w, h, { active = false } = {}) {
  const [label, bg, fg, c, icon] = KIND[it.kind];
  const badgeRight = it.pinned ? 40 : 14;
  let body;
  if (it.kind === 'image') {
    body = `<div class="body" style="background:url(${CHECKER});background-size:cover">
      <div style="position:absolute;inset:0;background:url(${it.img}) center/contain no-repeat"></div>
      <div class="row" style="position:absolute;bottom:10px;left:0;right:0;justify-content:center;gap:4px">
        <span class="dockbadge">PNG</span><span class="dockbadge">${it.dims}</span><span class="dockbadge">${it.meta}</span></div></div>`;
  } else if (it.kind === 'link') {
    body = `<div class="body"><div style="position:absolute;left:0;right:0;top:0;bottom:54px;background:url(${it.img}) center/cover"></div>
      <div class="ell" style="position:absolute;left:12px;right:12px;bottom:28px;font-size:14.5px;font-weight:700">${it.title}</div>
      <div class="ell" style="position:absolute;left:12px;right:12px;bottom:9px;font-size:12.5px;color:var(--muted)">${it.detail}</div></div>`;
  } else if (it.kind === 'file') {
    const prog = it.progress != null ? `<div style="position:absolute;left:14px;right:14px;bottom:58px;height:6px;border-radius:3px;background:var(--sc);overflow:hidden"><div style="width:${Math.round(it.progress * 100)}%;height:100%;border-radius:3px;background:var(--purple)"></div></div>` : '';
    body = `<div class="body">
      <div style="position:absolute;left:0;right:0;top:0;bottom:${it.progress != null ? 72 : 54}px;display:flex;align-items:center;justify-content:center;background:var(--bg)">
        <div style="position:relative;width:64px;height:76px;border-radius:14px;background:var(--purplebg);display:flex;align-items:center;justify-content:center">${ic('file', 'var(--purple)', 34)}
          <span style="position:absolute;bottom:-9px;padding:2px 8px;border-radius:9px;background:var(--purple);color:var(--surface);font-size:11px;font-weight:800">${it.ext}</span></div></div>
      ${prog}
      <div class="ell" style="position:absolute;left:12px;right:12px;bottom:28px;font-size:14.5px;font-weight:700">${it.name}</div>
      <div class="ell" style="position:absolute;left:12px;right:12px;bottom:9px;font-size:12.5px;color:var(--muted)">${it.progress != null ? `Receiving from Mac Studio · ${Math.round(it.progress * 100)}%` : it.meta}</div></div>`;
  } else {
    const mono = it.kind === 'html' || it.detail.startsWith('cargo') ? 'font-family:ui-monospace,Menlo,monospace;font-size:13.5px;' : '';
    body = `<div class="body"><div class="txt" style="${mono}">${it.detail.replace(/</g, '&lt;')}</div><div class="meta">${it.meta}</div></div>`;
  }
  return `<div class="tile${active ? ' active' : ''}" style="width:${w}px;height:${h}px">
    <div class="head" style="background:var(--${bg});color:var(--${fg})"><div class="t">${label}</div><div class="a">${it.age}</div>
      <div class="badge" style="right:${badgeRight}px;background:color-mix(in srgb,var(--surface) 78%,transparent)">${ic(icon, `var(--${c})`, 19)}</div>
      ${it.pinned ? `<div class="pin">${ic('pin', 'var(--onp)', 13)}</div>` : ''}</div>${body}</div>`;
}

function srow(r, sync = false) {
  const h = r.d ? 72 : 60;
  let trail = '';
  if (r.a === 'toggle') trail = `<div class="sw ${r.on ? 'on' : 'off'}"><span>${r.on ? ic('check', 'var(--primary)', 14) : ''}</span></div>`;
  else if (r.a === 'open') trail = (r.t ? `<span style="color:var(--muted);font-size:13px">${r.t}</span>` : '') + ic('next', 'var(--muted)', 16);
  else if (r.a === 'info') trail = `<span style="color:var(--muted);font-size:13px">${r.t || ''}</span>`;
  else if (r.a === 'choice') trail = `<div class="choice">${r.c.map((x, i) => `<div class="${i === r.cur ? 'on' : ''}">${x}</div>`).join('')}</div>`;
  else if (r.a === 'number') trail = `<div class="stepper"><b>−</b><span>${r.n}</span><b style="${r.atMax ? 'opacity:.36' : ''}">+</b></div>`;
  return `<div class="srow" style="height:${h}px">${r.i ? `<div class="bub" style="background:color-mix(in srgb,var(--${r.tint}) 13%,transparent)">${ic(r.i, `var(--${r.tint})`, 19)}</div>` : ''}
    <div class="grow"><div class="l ell">${r.l}</div>${r.d ? `<div class="d ell">${r.d}</div>` : ''}</div>${trail}</div>`;
}
const card = (rows) => `<div class="card">${rows.map((r) => srow(r)).join('')}</div>`;

function dev(name, platform, icon, tint, local = false, extra = '') {
  return `<div class="dev"><div class="av" style="background:var(--${tint}bg)">${ic(icon, `var(--${tint})`, 22)}</div>
    <div class="grow"><div class="row" style="gap:8px"><span class="n ell">${name}</span>${local ? '<span class="tag" style="background:var(--greenbg);color:var(--greenfg)">This device</span>' : ''}</div>
    <div class="p ell">${platform}</div></div>${extra}</div>`;
}

const status = () => `<div class="status"><span>9:41</span><span class="dots">
  <svg width="17" height="13" viewBox="0 0 17 13"><path d="M8.5 13 0 3.6C2.3 1.4 5.3 0 8.5 0s6.2 1.4 8.5 3.6z" fill="currentColor"/></svg>
  <svg width="15" height="13" viewBox="0 0 15 13"><path d="M15 0v13H0z" fill="currentColor"/></svg>
  <svg width="24" height="13" viewBox="0 0 24 13"><rect x=".5" y=".5" width="20" height="12" rx="3.5" fill="none" stroke="currentColor"/><rect x="2.5" y="2.5" width="13" height="8" rx="2" fill="currentColor"/><rect x="21.5" y="4" width="2" height="5" rx="1" fill="currentColor"/></svg></span></div>`;
const gesture = '<div class="gesture"><span></span></div>';

const FILTERS = [['All types', 'filter', 'muted'], ['Text', 'text', 'blue'], ['Link', 'link', 'green'], ['HTML', 'html', 'yellow'], ['Image', 'image', 'red'], ['File', 'file', 'purple']];
const filterChips = (on = 0) => FILTERS.map(([l, i, c], k) => `<div class="chip${k === on ? ' on' : ''}">${ic(i, k === on ? 'var(--onsel)' : `var(--${c})`, 16)}${l}</div>`).join('');
const segmented = (on = 0) => `<div class="seg">${[['Clips', 'clipboard'], ['Emoji', 'emoji'], ['Symbols', 'symbols']].map(([l, i], k) => `<div class="${k === on ? 'on' : ''}">${ic(i, k === on ? 'var(--onsel)' : 'var(--muted)', 16)}${l}</div>`).join('')}</div>`;

// ---------- phone (Galaxy Z Fold 7 cover screen, 412 × 960 dp) ----------
const PW = 412, PH = 960;
function phoneHistory(theme, { sheet = false, fabMenu = false } = {}) {
  const w = PW - 32;
  const list = [
    `<div class="section">Pinned</div>`, tile(ITEMS[0], w, 150),
    `<div class="section" style="margin-top:6px">Recent</div>`,
    tile(FILE2, w, 214), tile(ITEMS[1], w, 230, { active: sheet }), tile(FILE1, w, 196), tile(ITEMS[2], w, 236),
  ].join('<div style="height:12px"></div>');
  const overlay = sheet ? `<div style="position:absolute;inset:0;background:var(--scrim)"></div>
    <div style="position:absolute;left:0;right:0;bottom:0;background:var(--surface);border-radius:28px 28px 0 0;padding:10px 16px 36px">
      <div style="width:32px;height:4px;border-radius:2px;background:var(--outline);margin:4px auto 14px"></div>
      <div class="row" style="gap:12px;padding:0 8px 14px">
        <div class="bub" style="width:40px;height:40px;border-radius:20px;background:var(--greenbg);display:flex;align-items:center;justify-content:center">${ic('link', 'var(--green)', 20)}</div>
        <div class="grow"><div style="font-weight:700;font-size:15px">Material 3 Expressive</div><div class="ell" style="font-size:12.5px;color:var(--muted)">m3.material.io · Just now</div></div></div>
      ${[['copy', 'Copy'], ['cut', 'Cut'], ['edit', 'Edit'], ['pin', 'Pin'], ['delete', 'Delete', 'red']].map(([i, l, c]) =>
        `<div class="sheetrow" style="${c ? 'color:var(--red)' : ''}">${ic(i, c ? 'var(--red)' : 'var(--primary)', 20)}${l}</div>`).join('')}
    </div>` : '';
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">${status()}
    <div class="row" style="gap:8px;padding:6px 12px 0 8px">
      <div class="iconbtn">${ic('menu', 'var(--text)', 22)}</div>
      <div class="search grow">${ic('search', 'var(--primary)', 18)}Search clipboard</div>
      <div class="iconbtn tonal" style="position:relative">${ic('devices', 'var(--primary)', 19)}<span style="position:absolute;right:7px;top:7px;width:9px;height:9px;border-radius:5px;background:var(--green);border:2px solid var(--sc)"></span></div>
    </div>
    <div class="row" style="gap:8px;padding:14px 16px 4px;overflow:hidden">${filterChips(0)}</div>
    <div style="padding:2px 16px 0">${list}</div>
    ${fabMenu ? `<div style="position:absolute;inset:0;background:var(--scrim)"></div>
      <div class="col" style="position:absolute;right:16px;bottom:108px;gap:10px;align-items:flex-end">
        ${[['Add file', 'file', 'purple'], ['Add photo', 'image', 'red']].map(([l, i, c]) => `<div class="row" style="height:56px;border-radius:28px;background:var(--surface);padding:0 22px 0 16px;gap:12px;font-size:15px;font-weight:700;box-shadow:0 3px 10px #00000030"><span style="width:36px;height:36px;border-radius:18px;background:var(--${c}bg);display:flex;align-items:center;justify-content:center">${ic(i, `var(--${c})`, 20)}</span>${l}</div>`).join('')}
      </div>
      <div class="fab" style="right:16px;bottom:40px;background:var(--primary);border-radius:28px">${ic('close', 'var(--onp)', 24)}</div>`
    : `<div class="fab" style="right:16px;bottom:40px">${ic('add', 'var(--onsel)', 24)}</div>`}
    ${overlay}${gesture}</div>`;
}

function phoneSearch(theme) {
  const w = PW - 32;
  const mark = (t) => t.replace(/(review)/gi, '<mark style="background:var(--sel);color:var(--onsel);border-radius:4px;padding:0 2px">$1</mark>');
  const f = { ...FILE1, name: mark(FILE1.name) };
  const t = { ...ITEMS[5], detail: 'Reminder: the Thursday REVIEWMARK moved to 15:30. Bring the latency numbers from the Windows ARM build and the Fold screenshots.' };
  const textTile = tile(t, w, 170).replace('REVIEWMARK', '<mark style="background:var(--sel);color:var(--onsel);border-radius:4px;padding:0 2px">review</mark>');
  const f2 = { kind: 'file', age: '2 days ago', name: 'sprint-checklist.md', ext: 'MD', meta: 'Markdown · 18 KB · “…final review on Friday…”' };
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">${status()}
    <div class="row" style="gap:8px;padding:6px 12px 0 8px">
      <div class="iconbtn">${ic('back', 'var(--text)', 22)}</div>
      <div class="search grow" style="background:var(--surface);border:1.5px solid var(--primary);color:var(--text);box-shadow:0 2px 12px #0b57d01f">${ic('search', 'var(--primary)', 18)}<span class="grow">review<span style="display:inline-block;width:1.5px;height:18px;background:var(--primary);vertical-align:middle;margin-left:1px"></span></span>${ic('close', 'var(--muted)', 18)}</div>
    </div>
    <div class="row" style="gap:8px;padding:14px 16px 4px;overflow:hidden">${filterChips(0)}</div>
    <div class="section" style="padding:0 16px">3 results</div>
    <div class="col" style="padding:2px 16px 0;gap:12px">${tile(f, w, 196)}${tile(f2, w, 196)}${textTile}</div>
    ${gesture}</div>`;
}
function phoneDrawer(theme) {
  const items = [['Devices', 'devices'], ['Pairing', 'key'], ['OCR', 'text'], ['Settings', 'settings']];
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">
    <div style="position:absolute;inset:0;filter:saturate(.9)">${phoneHistory(theme).replace(/^<div class="screen [a-z]+"/, '<div class="screen"')}</div>
    <div style="position:absolute;inset:0;background:var(--scrim)"></div>
    <div class="col" style="position:absolute;left:0;top:0;bottom:0;width:300px;background:var(--sidebar);border-radius:0 24px 24px 0;padding:48px 12px 34px">
      <div class="row" style="gap:10px;height:52px;padding-left:12px"><img src="${LOGO}" width="30" height="30"><span style="font-size:19px;font-weight:700">FeatherClip</span></div>
      <div class="row" style="gap:8px;margin:6px 4px 14px;padding:10px 12px;border-radius:16px;background:var(--surface)">
        <span style="width:10px;height:10px;border-radius:5px;background:var(--green)"></span>
        <div class="grow"><div style="font-size:13.5px;font-weight:700">Sync on</div><div style="font-size:12px;color:var(--muted)">3 paired devices · end-to-end encrypted</div></div></div>
      <div class="nav on">${ic('clipboard', 'var(--onsel)', 20)}Clipboard history</div>
      ${items.map(([l, i]) => `<div class="nav">${ic(i, 'var(--muted)', 20)}${l}</div>`).join('')}
      <div class="grow"></div><div style="height:1px;background:var(--os);margin:6px 8px"></div>
      ${[['About', 'info'], ['Change log', 'changelog'], ['Updates', 'update']].map(([l, i]) => `<div class="nav">${ic(i, 'var(--muted)', 20)}${l}</div>`).join('')}
      <div class="nav" style="color:var(--red)">${ic('quit', 'var(--red)', 20)}Quit</div>
    </div></div>`;
}

const back = (title, right = '') => `<div class="topbar"><div class="iconbtn">${ic('back', 'var(--text)', 22)}</div><span class="title grow">${title}</span>${right}</div>`;

function phoneDevices(theme) {
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">${status()}
    ${back('Devices', `<div class="iconbtn">${ic('add', 'var(--text)', 22)}</div>`)}
    <div class="col" style="padding:4px 16px;gap:10px">
      ${dev('Fold 7', 'Android 16 · 192.168.1.42', 'phone', 'blue', true)}
      <div class="section" style="margin-top:8px">My devices</div>
      ${dev('Mac Studio', 'macOS · online', 'laptop', 'green', false, ic('next', 'var(--muted)', 16))}
      ${dev('Book4 Edge', 'Linux · online', 'linux', 'green', false, ic('next', 'var(--muted)', 16))}
      ${dev('Surface Laptop', 'Windows · last seen 2 hours ago', 'windows', 'yellow', false, ic('next', 'var(--muted)', 16))}
      <div class="row" style="margin-top:8px"><div class="section grow">Nearby devices</div><div class="iconbtn">${ic('update', 'var(--primary)', 19)}</div></div>
      <div class="card" style="padding:22px;text-align:center">
        <div style="width:58px;height:58px;border-radius:29px;background:var(--sc);display:flex;align-items:center;justify-content:center;margin:0 auto 12px">${ic('offline', 'var(--primary)', 28)}</div>
        <div style="font-weight:700;font-size:16px">No nearby devices</div>
        <div style="font-size:13.5px;color:var(--muted);margin-top:8px">Open FeatherClip on another device on the same network.</div>
        <div style="height:1px;background:var(--os);margin:16px 0 6px"></div>
        <div class="pill flat">Add device manually</div></div>
    </div>${gesture}</div>`;
}

const pairTabs = (on) => `<div class="choice" style="width:100%;height:44px;border-radius:22px;padding:4px">${['My code', 'Join a device'].map((x, i) => `<div class="${i === on ? 'on' : ''}" style="border-radius:18px;font-size:14px">${x}</div>`).join('')}</div>`;
async function phonePairing(theme) {
  let qr = await QR.toString('featherclip:pair?code=7K4Q-M2XD-9WPA&host=192.168.1.42&port=24940', { type: 'svg', margin: 0, errorCorrectionLevel: 'H', color: { dark: '#1f1f1f', light: '#ffffff' } });
  qr = qr.replace('<svg', '<svg width="128" height="128"');
  const tiles = [['7K4Q', 'blue'], ['M2XD', 'green'], ['9WPA', 'yellow']].map(([t, c]) =>
    `<div style="flex:1;height:58px;border-radius:18px;background:var(--${c}bg);color:var(--${c}fg);display:flex;align-items:center;justify-content:center;font:700 22px ui-monospace,Menlo,monospace;letter-spacing:1px">${t}</div>`).join('');
  const r = 30, C = 2 * Math.PI * r;
  const ring = `<svg width="76" height="76" viewBox="0 0 76 76"><circle cx="38" cy="38" r="${r}" fill="none" stroke="var(--sc)" stroke-width="7"/><circle cx="38" cy="38" r="${r}" fill="none" stroke="var(--primary)" stroke-width="7" stroke-linecap="round" stroke-dasharray="${C * 0.97} ${C}" stroke-dashoffset="0" transform="rotate(-90 38 38)"/><text x="38" y="43" text-anchor="middle" font-size="15" font-weight="700" fill="currentColor" font-family="sans-serif">4:52</text></svg>`;
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">${status()}${back('Pairing')}
    <div class="col" style="padding:4px 16px;gap:14px">
      ${pairTabs(0)}
      <div style="border-radius:28px;background:var(--sidebar);padding:20px 18px 18px">
        <div style="font-size:18px;font-weight:700">Your pairing code</div>
        <div style="font-size:13.5px;color:var(--muted);margin:4px 0 16px">Type it, or scan it, on your other FeatherClip device.</div>
        <div class="row" style="gap:8px">${tiles}</div>
        <div class="row" style="gap:16px;margin-top:18px;align-items:center">
          <div style="position:relative;width:152px;height:152px;padding:12px;background:#fff;border-radius:24px;flex:none;box-shadow:0 1px 3px #0000001f">${qr}
            <div style="position:absolute;left:58px;top:58px;width:36px;height:36px;border-radius:10px;background:#fff;display:flex;align-items:center;justify-content:center"><img src="${LOGO}" width="28" height="28"></div></div>
          <div class="col grow" style="align-items:center;gap:6px;color:var(--text)">${ring}<span style="font-size:12.5px;color:var(--muted)">Valid for</span></div>
        </div>
        <div class="row" style="gap:8px;margin-top:18px"><div class="pill tonal grow">${ic('copy', 'var(--onsel)', 16)}Copy code</div><div class="pill flat">${ic('update', 'var(--primary)', 16)}New code</div></div>
      </div>
      ${card([{ i: 'devices', tint: 'blue', l: 'Visible to new devices', d: 'Nearby FeatherClip devices can ask to pair', a: 'toggle', on: true }])}
    </div>${gesture}</div>`;
}
function phonePairJoin(theme) {
  const corner = (pos) => `<span style="position:absolute;width:34px;height:34px;border-color:#a8c7fa;border-style:solid;border-width:0;${pos}"></span>`;
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">${status()}${back('Pairing')}
    <div class="col" style="padding:4px 16px;gap:14px">
      ${pairTabs(1)}
      <div style="position:relative;height:330px;border-radius:28px;overflow:hidden;background:radial-gradient(circle at 40% 35%,#5b6470,#2a2f36 70%)">
        <div style="position:absolute;left:96px;top:70px;width:188px;height:188px;border-radius:14px;background:#ffffff14"></div>
        ${corner('left:80px;top:54px;border-top-width:5px;border-left-width:5px;border-top-left-radius:18px')}
        ${corner('right:80px;top:54px;border-top-width:5px;border-right-width:5px;border-top-right-radius:18px')}
        ${corner('left:80px;top:242px;border-bottom-width:5px;border-left-width:5px;border-bottom-left-radius:18px')}
        ${corner('right:80px;top:242px;border-bottom-width:5px;border-right-width:5px;border-bottom-right-radius:18px')}
        <div class="row" style="position:absolute;left:12px;right:12px;bottom:12px;gap:10px;padding:10px 14px;border-radius:18px;background:#1f1f1fb3;color:#fff;font-size:13px">${ic('info', '#fff', 18)}Point the camera at the code on the other device's Pairing page</div>
      </div>
      <div class="section">Or type the code</div>
      <div class="row" style="gap:8px">${['7K4Q', 'M2', ''].map((t, i) => `<div style="flex:1;height:54px;border-radius:16px;border:${i === 1 ? '2px solid var(--primary)' : '1px solid var(--outline)'};background:${i === 1 ? 'var(--surface)' : 'var(--sc)'};display:flex;align-items:center;justify-content:center;font:700 20px ui-monospace,Menlo,monospace;color:var(--text)">${t}${i === 1 ? '<span style="width:2px;height:22px;background:var(--primary);margin-left:2px"></span>' : ''}</div>`).join('')}</div>
      <div class="pill primary" style="height:48px;border-radius:24px;font-size:15px">Connect</div>
    </div>${gesture}</div>`;
}
function phoneRecording(theme) {
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">${status()}${back('Recording')}
    <div class="col" style="padding:4px 16px;gap:10px">
      <div style="border-radius:24px;background:var(--yellowbg);color:var(--yellowfg);padding:16px 18px">
        <div class="row" style="gap:10px">${ic('shield', 'var(--yellowfg)', 22)}<span style="font-size:16px;font-weight:700">Background capture is off</span></div>
        <div style="font-size:13.5px;margin:8px 0 14px;line-height:1.4">Android only lets FeatherClip notice copies made in other apps through Accessibility. Turn it on once and FeatherClip keeps recording and syncing in the background.</div>
        <div class="row" style="gap:8px"><div class="pill" style="background:var(--yellowfg);color:var(--yellowbg)">Turn on</div><div class="pill flat" style="color:var(--yellowfg)">What it can see</div></div>
      </div>
      <div class="section">Clipboard</div>
      ${card([{ i: 'clipboard', tint: 'green', l: 'Monitor clipboard from all apps', a: 'toggle', on: true },
        { i: 'shield', tint: 'yellow', l: 'Background capture', d: 'Accessibility · off', a: 'open' },
        { i: 'rocket', tint: 'purple', l: 'Keep running in the background', d: 'Battery use: Unrestricted', a: 'open' },
        { i: 'link', tint: 'blue', l: 'Link previews', a: 'toggle', on: true }])}
    </div>${gesture}</div>`;
}

const SETTINGS_GENERAL = [
  { i: 'palette', tint: 'blue', l: 'Appearance', d: 'Theme and history layout', a: 'open' },
  { i: 'rocket', tint: 'purple', l: 'Launch at startup', d: 'Start sync in the background after reboot', a: 'toggle', on: true },
];
const SETTINGS_CLIP = [
  { i: 'clipboard', tint: 'green', l: 'Recording', d: 'Monitoring, link preview, pasting', a: 'open' },
  { i: 'sync', tint: 'blue', l: 'Sync', d: 'Discovery, encryption, delivery', a: 'open' },
  { i: 'storage', tint: 'yellow', l: 'Storage', d: 'Statistics, size limits, automatic cleanup', a: 'open' },
  { i: 'file', tint: 'purple', l: 'Files', d: 'Save location, size limit', a: 'open' },
];
function phoneFiles(theme) {
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">${status()}${back('Files')}
    <div class="col" style="padding:4px 16px;gap:8px">
      <div class="section">Received and added files</div>
      ${card([{ i: 'folder', tint: 'purple', l: 'Save files to', d: 'Internal storage › Download › FeatherClip', a: 'open' },
        { i: 'storage', tint: 'purple', l: 'Size limit per file', d: 'Up to 512 MB', a: 'number', n: '512 MB', atMax: true }])}
      <div class="row" style="gap:10px;padding:12px 16px;border-radius:18px;background:var(--sidebar);font-size:13px;color:var(--muted);margin-top:4px;align-items:flex-start">${ic('info', 'var(--primary)', 18, 'margin-top:1px')}<span>Files join sync only when you add them with <b style="color:var(--text)">+ › Add file</b>. Copying or cutting files in other apps is never recorded or synced.</span></div>
      <div class="section" style="margin-top:8px">On this device</div>
      ${card([{ i: 'file', tint: 'purple', l: 'Files in history', a: 'info', t: '14 · 1.3 GB' },
        { i: 'delete', tint: 'red', l: 'Remove synced files', d: 'Pinned files are kept', a: 'open' }])}
    </div>${gesture}</div>`;
}
function phoneSettings(theme) {
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">${status()}${back('Settings')}
    <div class="col" style="padding:4px 16px;gap:8px">
      <div class="section">General</div>${card(SETTINGS_GENERAL)}
      <div class="section" style="margin-top:8px">Clipboard</div>${card(SETTINGS_CLIP)}
      <div class="section" style="margin-top:8px">Appearance</div>
      ${card([{ i: 'palette', tint: 'blue', l: 'Theme', a: 'choice', c: ['Light', 'System', 'Dark'], cur: 1 },
        { i: 'font', tint: 'purple', l: 'Font', a: 'choice', c: ['Default', 'Sans', 'Mono'], cur: 0 }])}
    </div>${gesture}</div>`;
}

function phoneSync(theme) {
  return `<div class="screen ${theme}" style="width:${PW}px;height:${PH}px">${status()}${back('Sync')}
    <div class="col" style="padding:4px 16px;gap:8px">
      <div class="section">Sync options</div>
      ${card([{ i: 'shield', tint: 'green', l: 'Encrypted sync', a: 'info', t: 'Always on' }])}
      <div class="row" style="gap:10px;padding:12px 16px;border-radius:18px;background:var(--sidebar);font-size:13px;color:var(--muted);margin-top:4px">${ic('info', 'var(--primary)', 18)}Text, links, HTML and images always sync both ways with every paired device and land on its clipboard, ready to paste. Missed clips are delivered when a device comes back.</div>
      ${card([{ i: 'key', tint: 'muted', l: 'Sync port', a: 'open', t: '24940 ' }])}
    </div>${gesture}</div>`;
}

// ---------- unfolded inner screen (≈ 750 × 832 dp) ----------
const IW = 750, IH = 832;
function sidebar(active, w = 200, desktop = false) {
  const nav = desktop ? [['Devices', 'devices'], ['Pairing', 'key'], ['Shortcuts', 'keyboard'], ['OCR', 'text'], ['Settings', 'settings']]
    : [['History', 'clipboard'], ['Devices', 'devices'], ['Pairing', 'key'], ['OCR', 'text'], ['Settings', 'settings']];
  return `<div class="col" style="width:${w}px;flex:none;background:var(--sidebar);padding:18px 10px 14px;gap:4px">
    <div class="row" style="gap:10px;height:44px;padding-left:8px"><img src="${LOGO}" width="28" height="28"><span style="font-size:16px;font-weight:700">FeatherClip</span></div>
    <div style="height:8px"></div>
    ${nav.map(([l, i]) => `<div class="nav${l === active ? ' on' : ''}" style="height:40px;font-size:13.5px">${ic(i, l === active ? 'var(--onsel)' : 'var(--muted)', 18)}${l}</div>`).join('')}
    <div class="grow"></div><div style="height:1px;background:var(--os);margin:4px 0 6px"></div>
    ${[['About', 'info'], ['Change log', 'changelog'], ['Updates', 'update']].map(([l, i]) => `<div class="nav" style="height:40px;font-size:13.5px">${ic(i, 'var(--muted)', 18)}${l}</div>`).join('')}
    <div class="nav" style="height:40px;font-size:13.5px;color:var(--red)">${ic('quit', 'var(--red)', 18)}Quit</div></div>`;
}
function innerHistory(theme) {
  const lw = 250;
  const it = ITEMS[2];
  return `<div class="screen ${theme} col" style="width:${IW}px;height:${IH}px">${status()}
    <div class="row grow" style="align-items:stretch;min-height:0">${sidebar('History', 176)}
      <div class="col" style="width:${lw + 28}px;flex:none;padding:12px 14px 0;gap:10px;overflow:hidden">
        <div class="search" style="height:44px">${ic('search', 'var(--primary)', 18)}Search clipboard</div>
        <div class="row" style="gap:6px;overflow:hidden">${filterChips(0)}</div>
        ${tile(ITEMS[0], lw, 160)}${tile(ITEMS[1], lw, 196)}${tile(ITEMS[2], lw, 190, { active: true })}${tile(ITEMS[3], lw, 120)}
      </div>
      <div class="col grow" style="padding:12px 14px 30px 4px">
        <div class="card col grow" style="border-radius:28px">
          <div class="row" style="height:64px;padding:0 10px 0 20px;background:var(--redbg);color:var(--redfg);gap:10px">
            <div class="grow"><div style="font-size:17px;font-weight:700">Image</div><div style="font-size:12.5px;opacity:.75">4 minutes ago</div></div>
            <div class="iconbtn">${ic('pin', 'var(--redfg)', 20)}</div><div class="iconbtn">${ic('more', 'var(--redfg)', 22)}</div></div>
          <div class="grow" style="background:url(${CHECKER});background-size:cover;position:relative"><div style="position:absolute;inset:16px;background:url(${it.img}) center/contain no-repeat"></div></div>
          <div class="row" style="gap:6px;padding:12px 16px 4px"><span class="dockbadge">PNG</span><span class="dockbadge">2560 × 1440</span><span class="dockbadge">1.2 MB</span></div>
          <div class="row" style="gap:8px;padding:12px 16px 16px;flex-wrap:wrap">
            <div class="pill primary">${ic('copy', 'var(--onp)', 16)}Copy</div><div class="pill tonal">${ic('text', 'var(--onsel)', 16)}Copy text</div>
            <div class="grow"></div><div class="iconbtn tonal">${ic('delete', 'var(--red)', 19)}</div></div>
        </div></div>
    </div><div class="fab" style="left:${176 + lw + 28 - 72}px;bottom:40px">${ic('add', 'var(--onsel)', 24)}</div>${gesture}</div>`;
}
function innerSettings(theme) {
  return `<div class="screen ${theme} col" style="width:${IW}px;height:${IH}px">${status()}
    <div class="row grow" style="align-items:stretch;min-height:0">${sidebar('Settings', 196)}
      <div class="col grow" style="padding:14px 28px 0;gap:8px">
        <div style="font-size:26px;font-weight:500;margin:6px 0 10px">Settings</div>
        <div class="section">General</div>${card(SETTINGS_GENERAL)}
        <div class="section" style="margin-top:8px">Clipboard</div>${card(SETTINGS_CLIP)}
        <div class="section" style="margin-top:8px">Storage</div>
        ${card([{ i: 'storage', tint: 'yellow', l: 'Clean up by age', d: 'Pinned clips are kept', a: 'toggle', on: true },
          { i: 'image', tint: 'red', l: 'Keep images for', a: 'number', n: '30 days' }])}
      </div></div>${gesture}</div>`;
}

// ---------- desktop ----------
function desktopWindow(theme, platform, w = 860, h = 560) {
  const chrome = platform === 'mac'
    ? `<div class="row" style="position:absolute;left:16px;top:16px;gap:8px">${['#ff5f57', '#febc2e', '#28c840'].map((c) => `<span style="width:12px;height:12px;border-radius:6px;background:${c}"></span>`).join('')}</div>`
    : platform === 'win'
      ? `<div class="row" style="position:absolute;right:0;top:0;height:32px">${['—', '▢', '✕'].map((s) => `<span style="width:46px;text-align:center;font-size:12px;color:var(--muted)">${s}</span>`).join('')}</div>`
      : `<div class="row" style="position:absolute;right:10px;top:10px;gap:8px">${['—', '▢', '✕'].map((s) => `<span style="width:24px;height:24px;border-radius:12px;background:var(--sc);display:flex;align-items:center;justify-content:center;font-size:11px;color:var(--text)">${s}</span>`).join('')}</div>`;
  const localIcon = platform === 'mac' ? 'laptop' : platform === 'win' ? 'windows' : 'linux';
  const localName = platform === 'mac' ? ['Mac Studio', 'macOS · Apple silicon'] : platform === 'win' ? ['Surface Laptop', 'Windows 11 · Arm64'] : ['Book4 Edge', 'Ubuntu · Arm64'];
  const others = [['Mac Studio', 'macOS · online', 'laptop'], ['Book4 Edge', 'Linux · online', 'linux'], ['Surface Laptop', 'Windows · online', 'windows'], ['Fold 7', 'Android · online', 'phone']].filter((d) => d[0] !== localName[0]);
  return `<div class="screen ${theme} row" style="width:${w}px;height:${h}px;border-radius:${platform === 'win' ? 8 : 12}px;align-items:stretch;box-shadow:0 18px 50px #0000004d;border:1px solid var(--os)">
    ${sidebar('Devices', 192, true).replace('padding:18px', platform === 'mac' ? 'padding:44px' : 'padding:18px')}
    <div class="col grow" style="padding:${platform === 'mac' ? 30 : 40}px 30px 0;gap:10px">
      <div style="font-size:24px;font-weight:500;margin-bottom:6px">Devices</div>
      ${dev(localName[0], localName[1], localIcon, 'blue', true)}
      <div class="section" style="margin-top:6px">My devices</div>
      ${others.map(([n, p, i]) => dev(n, p, i, 'green', false, ic('next', 'var(--muted)', 16))).join('')}
      <div class="row" style="gap:8px;margin-top:6px"><div class="pill tonal">${ic('update', 'var(--onsel)', 16)}Search nearby devices</div><div class="pill flat">Add device manually</div></div>
    </div>${chrome}</div>`;
}
function dock(theme, w = 1180, { addMenu = false } = {}) {
  const h = 354, cs = h - 92;
  const tools = `<div class="row" style="gap:6px"><div class="iconbtn tonal" style="width:36px;height:36px">${ic('add', 'var(--text)', 18)}</div><div class="iconbtn tonal" style="width:36px;height:36px">${ic('settings', 'var(--text)', 18)}</div></div>`;
  const cards = [ITEMS[0], ITEMS[1], FILE1, ITEMS[2], ITEMS[4], ITEMS[5]];
  return `<div class="screen ${theme}" style="width:${w}px;height:${h}px;border-radius:28px 28px 0 0;border:1px solid var(--os);background:color-mix(in srgb,var(--bg) 97%,transparent)">
    <div class="row" style="gap:12px;padding:14px 18px 0;height:56px">
      <img src="${LOGO}" width="28" height="28">
      <div class="search grow" style="height:42px">${ic('search', 'var(--primary)', 18)}Search clipboard</div>
      <div style="width:248px">${segmented(0).replace('height:40px', '')}</div>
      <div class="chip" style="height:42px;border-radius:21px;width:112px;background:var(--sc);border-color:var(--os)">${ic('filter', 'var(--muted)', 16)}All types</div>${tools}</div>
    <div class="row" style="gap:14px;padding:18px 18px 0;align-items:flex-start">
      ${tile(cards[0], cs, cs)}<div style="width:1px;height:${cs - 20}px;background:var(--os);margin-top:10px"></div>
      ${cards.slice(1).map((c, k) => tile(c, cs, cs, { active: k === 0 })).join('')}</div>
    ${addMenu ? `<div class="menu" style="right:62px;top:60px;width:176px">${[['Add photo', 'image', 'red'], ['Add file', 'file', 'purple']].map(([l, i, c]) => `<div class="mi">${ic(i, `var(--${c})`, 17)}${l}</div>`).join('')}</div>` : ''}</div>`;
}
const WALL = {
  mac: 'linear-gradient(135deg,#3b5ba5,#7a4fa0 55%,#d9779b)',
  win: 'radial-gradient(circle at 30% 30%,#7ab8ff,#1f5fbf 50%,#0c2a63)',
  linux: 'linear-gradient(160deg,#2c001e,#77216f 60%,#e95420)',
};
function desktop(theme, platform) {
  const W = 1280, H = 820;
  const bar = platform === 'mac'
    ? `<div class="row" style="position:absolute;top:0;left:0;right:0;height:26px;background:#ffffff40;backdrop-filter:blur(20px);padding:0 14px;gap:18px;font-weight:600;font-size:13px;font-family:-apple-system,BlinkMacSystemFont,'Helvetica Neue',sans-serif;color:#fff"><span></span><span>FeatherClip</span><span style="font-weight:400">File</span><span style="font-weight:400">Edit</span><span class="grow"></span><img src="${LOGO}" width="16" height="16" style="filter:grayscale(1) brightness(3)"><span style="font-weight:400">Wed 25 Nov 9:41</span></div>`
    : platform === 'win'
      ? `<div class="row" style="position:absolute;bottom:0;left:0;right:0;height:48px;background:#202020e6;justify-content:center;gap:10px"><span style="width:28px;height:28px;border-radius:6px;background:linear-gradient(135deg,#4cc2ff,#0078d4)"></span><span style="width:28px;height:28px;border-radius:6px;background:#ffffff22"></span><img src="${LOGO}" width="26" height="26"><span style="position:absolute;right:16px;color:#fff;font:12px 'Segoe UI',sans-serif">9:41<br>25/11/2026</span></div>`
      : `<div class="row" style="position:absolute;top:0;left:0;right:0;height:30px;background:#000;justify-content:center;color:#fff;font:600 13px Ubuntu,sans-serif"><span style="position:absolute;left:14px;padding:2px 10px;border-radius:12px;background:#ffffff22">• • •</span>Nov 25 9:41<span class="row" style="position:absolute;right:14px;gap:10px"><img src="${LOGO}" width="16" height="16" style="filter:grayscale(1) brightness(3)"></span></div>`;
  const dockBottom = platform === 'win' ? 48 : 0;
  return `<div style="position:relative;width:${W}px;height:${H}px;overflow:hidden;background:${WALL[platform]};border-radius:10px">
    ${bar}<div style="position:absolute;left:70px;top:${platform === 'mac' ? 50 : 54}px">${desktopWindow(theme, platform, 820, platform === 'win' ? 400 : 420)}</div>
    <div style="position:absolute;left:50px;bottom:${dockBottom}px">${dock(theme, 1180, { addMenu: platform === 'mac' })}</div></div>`;
}

// ---------- assemble ----------
(async () => {
  const frames = [];
  const add = (group, id, caption, note, html) => frames.push({ group, id, caption, note, html });
  for (const t of ['light', 'dark']) {
    const T = t === 'dark' ? ' (dark)' : '';
    add('Android: Galaxy Z Fold 7, cover screen (folded)', `fold-cover-history-${t}`, `History${T}`, 'Home screen. One column of FeatherClip history cards (tonal type header, age, pin) with the type filter. No Emoji/Symbols on Android. + adds an image to the history. Top-right: devices with sync status.', phoneHistory(t));
  }
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-actions', 'Long-press a clip', 'FeatherClip\'s right-click menu as a bottom sheet: Copy, Cut, Edit, Pin, Delete (image clips also get Copy text).', phoneHistory('light', { sheet: true }));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-drawer', 'Navigation drawer', 'FeatherClip\'s sidebar as a drawer (☰). Shortcuts is left out on Android (no global keys).', phoneDrawer('light'));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-devices', 'Devices', 'This device, paired devices on every platform, nearby discovery, add manually.', phoneDevices('light'));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-pairing', 'Pairing: My code', 'Code split into three coloured tiles, QR with the feather mark, countdown ring. New wording.', await phonePairing('light'));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-pairing-join', 'Pairing: Join a device', 'Camera viewfinder with FeatherClip-blue corners; or type the code in three boxes.', phonePairJoin('light'));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-search', 'Search', 'Search finds files by name and type, and by text inside text-based files; matches are highlighted. Same search bar as before.', phoneSearch('light'));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-add-menu', 'Tap +', 'The same + button opens Add photo / Add file. This is the only way files enter sync.', phoneHistory('light', { fabMenu: true }));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-files', 'Settings › Files', 'Where received/added files are saved, and the per-file size limit (max 512 MB).', phoneFiles('light'));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-recording', 'Recording (background capture)', 'One-time setup card for Accessibility-based background capture; battery setting so Samsung does not stop the service.', phoneRecording('light'));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-settings', 'Settings', 'FeatherClip\'s settings cards (General / Clipboard), M3 switches and choice bars.', phoneSettings('light'));
  add('Android: Galaxy Z Fold 7, cover screen (folded)', 'fold-cover-sync-dark', 'Sync (dark)', 'Sync options. Every type always syncs (no per-type switches).', phoneSync('dark'));
  add('Android: Galaxy Z Fold 7, main screen (unfolded)', 'fold-inner-history', 'History, unfolded', 'Sidebar stays open; history list next to a large preview of the selected clip. + adds an image.', innerHistory('light'));
  add('Android: Galaxy Z Fold 7, main screen (unfolded)', 'fold-inner-settings-dark', 'Settings, unfolded (dark)', 'Same layout as the desktop main window.', innerSettings('dark'));
  add('Desktop: macOS (Apple silicon)', 'macos', 'macOS', 'Main window (Devices) + the bottom history dock with a File card; + opens Add photo / Add file.', desktop('light', 'mac'));
  add('Desktop: Windows 11 (Arm64)', 'windows-dark', 'Windows 11 Arm64 (dark)', 'Same window and dock; dock sits above the taskbar, tray icon in the taskbar.', desktop('dark', 'win'));
  add('Desktop: Linux (Arm64)', 'linux', 'Ubuntu / GNOME Arm64', 'Current FeatherClip 0.4.5 look (unchanged), shown for comparison.', desktop('light', 'linux'));

  let body = '', last = '';
  for (const f of frames) {
    if (f.group !== last) { body += `${last ? '</div>' : ''}<h1 class="group">${f.group}</h1><div class="sheet">`; last = f.group; }
    body += `<div class="frame" id="${f.id}"><div class="shot">${f.html}</div><div class="cap">${f.caption}<small>${f.note}</small></div></div>`;
  }
  body += '</div>';
  fs.writeFileSync(HTML_OUT, `<!doctype html><meta charset="utf-8"><title>FeatherClip mockups</title><style>${CSS}</style><body>${body}</body>`);

  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 2 });
  await page.goto('file://' + HTML_OUT);
  await page.waitForTimeout(300);
  for (const f of frames) await page.locator(`#${f.id} .shot`).screenshot({ path: path.join(OUT, `${f.id}.png`) });
  await page.screenshot({ path: path.join(ROOT, 'mockups/overview.png'), fullPage: true });
  await browser.close();
  console.log(`${frames.length} screens -> ${OUT}`);
})();
