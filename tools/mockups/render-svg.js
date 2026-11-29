const { chromium } = require('playwright');
const fs = require('fs');
(async () => {
  const [svg, out, size, extra] = process.argv.slice(2);
  const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: +size, height: +size } });
  const data = fs.readFileSync(svg, 'utf8');
  await p.setContent(`<html><body style="margin:0;background:transparent">${data.replace('<svg ', `<svg style="width:${size}px;height:${size}px;display:block" `)}</body></html>`);
  await p.screenshot({ path: out, omitBackground: true });
  await b.close();
})();
