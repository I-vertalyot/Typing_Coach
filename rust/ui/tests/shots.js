// Screenshots of every page (light and dark), printed as base64 between markers so they can be read from the CI log.
const { chromium } = require('playwright');
const http = require('http'); const fs = require('fs'); const path = require('path');
const DIST = path.resolve(process.argv[2] || 'dist');
const srv = http.createServer((req, res) => {
  let p = decodeURIComponent(req.url.split('?')[0]); if (p === '/') p = '/index.html';
  const f = path.join(DIST, p); if (!fs.existsSync(f)) { res.writeHead(404); return res.end(); }
  const t = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.svg': 'image/svg+xml' }[path.extname(f)] || 'application/octet-stream';
  res.writeHead(200, { 'Content-Type': t }); fs.createReadStream(f).pipe(res);
});
srv.listen(0, async () => {
  const URL = 'http://localhost:' + srv.address().port + '/';
  const b = await chromium.launch(); const page = await b.newPage({ viewport: { width: 1100, height: 760 } });
  await page.goto(URL); await page.waitForFunction(() => window.__ttReady === true);
  // some history so Progress has charts
  await page.evaluate(() => {
    const now = Date.now(), hist = [];
    for (let i = 0; i < 10; i++) hist.push({ id: 'h' + i, t: now - (10 - i) * 3600e3, k: 'drill', r: 'common', title: 'Common words', w: 45 + i * 2, a: 95 + (i % 4), c: 300, d: 120 });
    window.wasmBindings.ttSetState(JSON.stringify({ history: hist, dailyByDev: { d: { [new Date().toISOString().slice(0, 10)]: 600 } } }));
  });
  const shots = [['practice', '#practice'], ['learn', '#learn'], ['lesson', '#lesson-1'], ['progress', '#progress'], ['options', '#options']];
  for (const theme of ['light', 'dark']) {
    await page.evaluate(t => { document.documentElement.classList.toggle('force-dark', t === 'dark'); document.documentElement.classList.toggle('force-light', t === 'light'); }, theme);
    for (const [n, hash] of shots) {
      await page.evaluate(h => { location.hash = h; }, hash); await page.waitForTimeout(400);
      const buf = await page.screenshot({ type: 'jpeg', quality: 55 });
      console.log(`=====SHOT ${theme}-${n}=====`); console.log(buf.toString('base64').match(/.{1,900}/g).join('\n')); console.log('=====END=====');
    }
    if (theme === 'light') {
      await page.evaluate(() => { location.hash = '#lesson-1'; }); await page.waitForTimeout(300);
      await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner'); await page.waitForTimeout(300);
      const buf = await page.screenshot({ type: 'jpeg', quality: 55 });
      console.log('=====SHOT light-typing====='); console.log(buf.toString('base64').match(/.{1,900}/g).join('\n')); console.log('=====END=====');
      await page.keyboard.press('Escape');
    }
  }
  const css = fs.readdirSync(DIST).filter(f => f.endsWith('.css'));
  console.log('CSS files:', css.join(', '), css.map(f => fs.statSync(path.join(DIST, f)).size).join(', '));
  console.log('=====CSS=====');
  console.log(fs.readFileSync(path.join(DIST, css[0]), 'utf8').slice(0, 4000));
  console.log('=====END=====');
  await b.close(); srv.close();
});
