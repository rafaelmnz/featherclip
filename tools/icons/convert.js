// Converts FeatherClip's SVG icons (desktop/ui/icons + mockup extras) to Android vector drawables.
const fs = require('fs');
const path = require('path');
const s2v = require('svg2vectordrawable');
const ICONS = path.join(__dirname, '../../native/desktop/ui/icons');
const OUT = path.join(__dirname, '../../android/app/src/main/res/drawable');
const extra = require('./extra-paths.json');
const components = fs.readFileSync(path.join(__dirname, '../../android/app/src/main/java/app/featherclip/ui/Components.kt'), 'utf8');
const used = new Set(Array.from(components.matchAll(/R\.drawable\.ic_(\w+)/g), match => match[1]));
(async () => {
  const jobs = [];
  for (const f of fs.readdirSync(ICONS).filter((f) => f.endsWith('.svg'))) {
    jobs.push([path.basename(f, '.svg'), fs.readFileSync(path.join(ICONS, f), 'utf8'), false]);
  }
  for (const [name, d] of Object.entries(extra)) {
    jobs.push([name, `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="${d}" fill="#000000"/></svg>`, true]);
  }
  for (const [name, svg, fillBlack] of jobs) {
    if (!used.has(name.replace(/-/g, '_'))) continue;
    const xml = await s2v(svg, { floatPrecision: 3, fillBlack });
    fs.writeFileSync(path.join(OUT, `ic_${name.replace(/-/g, '_')}.xml`), xml);
  }
  console.log(`${jobs.length} icons`);
})();
