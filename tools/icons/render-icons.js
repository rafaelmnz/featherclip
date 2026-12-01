// Renders FeatherClip's icons from the two source SVGs in assets/icon, which are used as
// they are (never edited): featherclip.svg (app icon) and featherclip-topbar.svg (top bar,
// notification and monochrome icon). Usage: node tools/icons/render-icons.js [--macos | --windows]
// (--macos renders only native/macos/FeatherClip.icns; --windows only native/windows/FeatherClip.ico).
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const s2v = require('svg2vectordrawable');
const root = path.join(__dirname, '../..');
const main = fs.readFileSync(path.join(root, 'assets/icon/featherclip.svg'), 'utf8');
const topbar = fs.readFileSync(path.join(root, 'assets/icon/featherclip-topbar.svg'), 'utf8');
const linux = path.join(root, 'native/desktop/ui/icons');
const res = path.join(root, 'android/app/src/main/res');

// Places an SVG, unchanged, at `size` px in the middle of a `canvas` px square.
const page = (svg, canvas, size, background = 'transparent') => `<html><body style="margin:0;width:${canvas}px;height:${canvas}px;background:${background};display:flex;align-items:center;justify-content:center">${svg.replace('<svg ', `<svg style="width:${size}px;height:${size}px;display:block;flex:none" `)}</body></html>`;

(async () => {
  // CHROMIUM=<path> uses an existing Chromium instead of Playwright's download.
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || undefined });
  async function png(out, svg, canvas, size, background) {
    const p = await browser.newPage({ viewport: { width: canvas, height: canvas } });
    await p.setContent(page(svg, canvas, size, background));
    await p.screenshot({ path: out, omitBackground: !background });
    await p.close();
    console.log(path.relative(root, out));
  }
  if (process.argv.includes('--macos')) {
    // macOS app icon: the squircle (440 of 512 px in the SVG) drawn at Apple's 824 of 1024 px
    // grid, at every size of an .iconset, then packed with iconutil.
    const os = require('os');
    const iconset = fs.mkdtempSync(path.join(os.tmpdir(), 'featherclip-')) + '/FeatherClip.iconset';
    fs.mkdirSync(iconset);
    for (const size of [16, 32, 128, 256, 512]) {
      for (const scale of [1, 2]) {
        const pixels = size * scale;
        const name = `icon_${size}x${size}${scale === 2 ? '@2x' : ''}.png`;
        await png(path.join(iconset, name), main, pixels, Math.round(pixels * (824 / 1024) / (440 / 512)));
      }
    }
    await browser.close();
    const out = path.join(root, 'native/macos/FeatherClip.icns');
    require('child_process').execFileSync('iconutil', ['-c', 'icns', '-o', out, iconset]);
    fs.rmSync(path.dirname(iconset), { recursive: true });
    console.log(path.relative(root, out));
    return;
  }
  if (process.argv.includes('--windows')) {
    // Windows: the app icon at every size Explorer and the taskbar ask for, and the top-bar
    // mark for the notification area (tray) in white (dark taskbar) and near-black (light
    // taskbar), as macOS tints its template image. Each is one .ico of PNG entries.
    const os = require('os');
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'featherclip-'));
    async function ico(out, svg, sizes) {
      const images = [];
      for (const size of sizes) {
        const file = path.join(folder, `${path.basename(out)}-${size}.png`);
        await png(file, svg, size, size);
        images.push(fs.readFileSync(file));
      }
      const header = Buffer.alloc(6 + 16 * sizes.length);
      header.writeUInt16LE(0, 0);
      header.writeUInt16LE(1, 2);
      header.writeUInt16LE(sizes.length, 4);
      let offset = header.length;
      sizes.forEach((size, index) => {
        const entry = 6 + 16 * index;
        header.writeUInt8(size >= 256 ? 0 : size, entry);
        header.writeUInt8(size >= 256 ? 0 : size, entry + 1);
        header.writeUInt16LE(1, entry + 4);
        header.writeUInt16LE(32, entry + 6);
        header.writeUInt32LE(images[index].length, entry + 8);
        header.writeUInt32LE(offset, entry + 12);
        offset += images[index].length;
      });
      fs.writeFileSync(out, Buffer.concat([header, ...images]));
      console.log(path.relative(root, out));
    }
    const windows = path.join(root, 'native/windows');
    await ico(path.join(windows, 'FeatherClip.ico'), main, [16, 20, 24, 32, 40, 48, 64, 256]);
    const traySizes = [16, 20, 24, 32, 40, 48];
    await ico(path.join(windows, 'tray-dark-taskbar.ico'), topbar, traySizes);
    await ico(path.join(windows, 'tray-light-taskbar.ico'), topbar.replaceAll('#FFFFFF', '#1F1F1F'), traySizes);
    await browser.close();
    fs.rmSync(folder, { recursive: true });
    return;
  }
  // Linux: window, sidebar and /usr/share/pixmaps icon; GNOME top bar (tray) icon.
  await png(path.join(linux, 'featherclip.png'), main, 512, 512);
  fs.writeFileSync(path.join(linux, 'featherclip.svg'), main);
  fs.writeFileSync(path.join(linux, 'featherclip-tray.svg'), topbar);
  fs.writeFileSync(path.join(linux, 'brand.svg'), topbar);
  await png(path.join(linux, 'featherclip-tray.png'), topbar, 64, 64);
  // Android: in-app logo, legacy launcher icon and the adaptive icon layers (432 px canvas,
  // the launcher shows the middle 288 px). The squircle is drawn a little larger than the
  // visible area so the launcher's own mask cuts inside its blue rim; the background layer
  // is the rim's gradient, so no other colour shows at the corners.
  const xxxhdpi = path.join(res, 'mipmap-xxxhdpi');
  await png(path.join(res, 'drawable/logo.png'), main, 256, 256);
  await png(path.join(xxxhdpi, 'ic_launcher.png'), main, 192, 192);
  await png(path.join(xxxhdpi, 'ic_launcher_foreground.png'), main, 432, Math.round(512 * 300 / 440));
  await png(path.join(xxxhdpi, 'ic_launcher_background.png'), '', 432, 0, 'linear-gradient(135deg,#1E6BFF 0%,#1252F0 52%,#2835D8 100%)');
  await png(path.join(xxxhdpi, 'ic_launcher_monochrome.png'), topbar, 432, 216);
  await browser.close();
  // Android status bar (notification) icon.
  const xml = await s2v(topbar, { floatPrecision: 3 });
  fs.writeFileSync(path.join(res, 'drawable/ic_brand.xml'),
    '<!-- FeatherClip top bar icon (assets/icon/featherclip-topbar.svg, unchanged): notification icon. -->\n' + xml);
  console.log('android/app/src/main/res/drawable/ic_brand.xml');
})();
