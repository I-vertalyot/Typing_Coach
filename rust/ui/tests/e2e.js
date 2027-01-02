// Browser tests for the Rust/WebAssembly interface (the same page the Mac app shows).
// Run: node rust/ui/tests/e2e.js <path to the built dist folder>
const { chromium } = require('playwright');
const http = require('http');
const fs = require('fs');
const path = require('path');

const DIST = path.resolve(process.argv[2] || path.join(__dirname, '..', 'dist'));
let failed = 0;
let lastPage = null;
const ok = (cond, msg) => { if (cond) console.log('  ok', msg); else { failed++; console.log('  FAIL', msg); } };

function serve() {
  const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.svg': 'image/svg+xml' };
  const srv = http.createServer((req, res) => {
    let p = decodeURIComponent(req.url.split('?')[0]);
    if (p === '/') p = '/index.html';
    const f = path.join(DIST, p);
    if (!f.startsWith(DIST) || !fs.existsSync(f)) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { 'Content-Type': types[path.extname(f)] || 'application/octet-stream' });
    fs.createReadStream(f).pipe(res);
  });
  return new Promise(r => srv.listen(0, () => r(srv)));
}

async function main() {
  const srv = await serve();
  const URL = 'http://localhost:' + srv.address().port + '/';
  const browser = await chromium.launch();
  const newPage = async (init, time) => {
    const ctx = await browser.newContext({ viewport: { width: 1200, height: 900 }, ...(time ? { timezoneId: 'Europe/Prague' } : {}) });
    if (init) await ctx.addInitScript(init);
    await ctx.route(/fonts\.(googleapis|gstatic)\.com/, r => r.abort());
    const page = await ctx.newPage();
    lastPage = page;
    if (time) await page.clock.install({ time: new Date(time) });
    page.errors = [];
    page.on('pageerror', e => page.errors.push(String(e)));
    page.on('console', m => { if (m.type() === 'error' && !/ERR_|net::|Failed to load/.test(m.text())) page.errors.push(m.text()); });
    await page.goto(URL);
    await page.waitForFunction(() => window.__ttReady === true);
    return { ctx, page };
  };
  const chars = (page) => page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
  const typeAll = async (page, { mistakes = 0 } = {}) => {
    const t = await chars(page);
    let m = mistakes;
    for (const c of t) {
      if (m > 0 && c !== ' ') { await page.keyboard.type(c === 'q' ? 'w' : 'q'); m--; }
      await page.keyboard.type(c);
    }
    await page.waitForSelector('.result:not([hidden])');
  };
  const state = (page) => page.evaluate(() => JSON.parse(window.wasmBindings ? window.wasmBindings.ttDebug('state') : '{}'));
  const go = async (page, hash) => { await page.evaluate(h => { location.hash = h; }, hash); await page.waitForTimeout(80); };

  console.log('1. Opens on Practice, top bar');
  {
    const { ctx, page } = await newPage();
    ok(await page.isVisible('.drills'), 'the app opens on the Practice page');
    ok((await page.textContent('.nav-link.on')).includes('Practice'), 'Practice is the active tab');
    ok(await page.isVisible('.timer-btn') && await page.isVisible('.today-chip'), 'timer and stopwatch in the top bar');
    ok(!(await page.isVisible('#sync-btn')), 'no "saved on this device" label in the top bar');
    ok(await page.evaluate(() => document.querySelector('.nav').getBoundingClientRect().top >= document.querySelector('.brand').getBoundingClientRect().bottom), 'the tabs are under the logo');
    ok(!(await page.$('.drill:has-text("Steno")')), 'no Steno basics');
    const looks = await page.evaluate(() => ({
      drills: getComputedStyle(document.querySelector('.drills')).display,
      chip: getComputedStyle(document.querySelector('.len-btn')).borderRadius,
      sheets: [...document.styleSheets].reduce((n, sh) => { try { return n + sh.cssRules.length; } catch (e) { return n; } }, 0),
    }));
    ok(looks.drills === 'grid' && looks.chip !== '0px' && looks.sheets > 300, 'the stylesheet is applied: ' + JSON.stringify(looks));
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('2. Learn and a lesson');
  {
    const { ctx, page } = await newPage();
    await go(page, '#learn'); await page.waitForSelector('.lessons');
    ok(await page.$$eval('.lesson-row', e => e.length) === 16, '16 lessons');
    ok(!/claude/i.test(await page.textContent('#app')), 'no Claude mentions');
    await go(page, '#lesson-1'); await page.waitForSelector('.lesson-grid');
    ok(await page.$$eval('.key.is-new', e => e.length) >= 7, 'new keys marked on the keyboard');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
    const t = await chars(page);
    ok(/^[fj]{5} [fj]{5} [fj]{5} [dk]{5}/.test(t) && t.length > 250 && t.length < 345, 'lesson 1 is one line, new keys first: ' + t.slice(0, 24));
    ok((await page.textContent('.ty-hint')).includes((t[0] === 'f' ? 'left' : 'right') + ' index finger'), 'hint names the finger');
    ok(await page.waitForSelector(`.key.next[data-code="Key${t[0].toUpperCase()}"]`, { timeout: 3000 }).catch(() => null), 'next key lit on the keyboard');
    await page.keyboard.type(t[0]);
    ok(await page.$('.ch.done'), 'typed character marked');
    await page.keyboard.type('x');
    ok(await page.$('.ch.slip'), 'a wrong key is marked, the cursor waits');
    ok(await page.$eval('.ch.slip', e => { const p = document.createElement('i'); p.style.color = 'var(--mark)'; e.append(p); const m = getComputedStyle(p).color; p.remove(); const s = getComputedStyle(e); return s.color === m && s.textDecorationLine === 'none'; }), 'the mistake is orange, without a wavy line');
    await page.keyboard.type(t.slice(1)); await page.waitForSelector('.result:not([hidden])');
    ok((await page.textContent('.result')).includes('keys per minute'), 'result in keys per minute');
    const st = await state(page);
    ok(st.history.length === 1 && st.lessons['st-home'].ex['0'].s >= 1, 'lesson saved with stars');
    ok(/Your first record here: \d+ KPM/.test(await page.textContent('.res-record')), 'the first result is the record');
    ok(!Object.keys(Object.values(st.wordsByDev || {})[0] || {}).some(k => /^w_(.)\1*(.)(\1|\2)*$/.test(k) && k.length === 7), 'key patterns are not words');
    await page.click('.result .btn >> text=Try again'); await page.waitForSelector('.tt-inner');
    for (const c of t) { await page.keyboard.type(c); await page.waitForTimeout(4); }
    await page.waitForSelector('.result:not([hidden])');
    ok(/Record: \d+ KPM\. (\d+% (slower|faster) than|The same speed as) last time/.test(await page.textContent('.res-record')) || /New record/.test(await page.textContent('.res-record')), 'compared with the record and last time: ' + await page.textContent('.res-record'));
    await page.keyboard.press('Enter'); await page.waitForFunction(() => /Lesson 2 of 16/.test(document.querySelector('.ty-head')?.textContent || ''));
    ok(await page.$('.tt-inner') && !(await page.$('.lesson-grid')), 'Enter: the next lesson starts at once');
    await typeAll(page);
    ok(true, 'lesson 2 typed');
    await page.keyboard.press('Enter'); await page.waitForFunction(() => /Lesson 3 of 16/.test(document.querySelector('.ty-head')?.textContent || ''));
    ok(true, 'Enter: and lesson 3');
    await page.keyboard.press('Escape'); await page.waitForSelector('.lesson-grid');
    ok((await page.textContent('.lesson-head')).includes('Lesson 3 of 16'), 'Esc goes to the page of this lesson');
    {
      // new words: on the lesson page and after the lesson
      const shown = () => page.textContent('.line-preview');
      const standard = await shown();
      ok(!(await page.$('text=Standard words')), 'standard words at first');
      await page.click('#new-words'); const one = await shown();
      await page.click('#new-words'); const two = await shown();
      ok(one !== standard && two !== one && two.length > 200 && two.length < 345, 'New words: another line each time: ' + two.slice(0, 50));
      await page.reload(); await page.waitForSelector('.line-preview');
      ok((await shown()) === two, 'the new words stay after a restart');
      await go(page, '#lesson-4'); await page.waitForFunction(() => /Lesson 4 of 16/.test(document.querySelector('.lesson-head')?.textContent || ''));
      ok(!(await page.$('text=Standard words')), 'other lessons keep their own words');
      await go(page, '#lesson-3'); await page.waitForSelector('text=Standard words');
      await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
      ok((await chars(page)) === two, 'the lesson uses the new words');
      await typeAll(page);
      await page.click('.result .btn >> text=New words'); await page.waitForSelector('.tt-inner');
      ok((await chars(page)) !== two && (await page.textContent('.ty-head')).includes('Lesson 3 of 16'), 'New words after the lesson: the same lesson, another line');
      await page.keyboard.press('Escape'); await page.waitForSelector('.lesson-grid');
      await page.click('text=Standard words');
      ok((await shown()) === standard && !(await page.$('text=Standard words')), 'Standard words brings the first line back');
      await go(page, '#lesson-16'); await page.waitForFunction(() => /Lesson 16 of 16/.test(document.querySelector('.lesson-head')?.textContent || ''));
      await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner'); await typeAll(page);
      await page.keyboard.press('Enter'); await page.waitForFunction(() => /Phrases/.test(document.querySelector('.ty-head')?.textContent || ''));
      ok(true, 'after the last lesson Enter starts Phrases');
      await page.keyboard.press('Escape'); await page.waitForSelector('.lessons');
      await go(page, '#lesson-1'); await page.waitForSelector('.lesson-grid');
    }
    ok(true, 'Esc leaves the lesson');
    await page.keyboard.press('Escape'); await page.waitForSelector('.lessons');
    ok(true, 'Esc on a lesson page goes to all lessons');
    ok((await page.textContent('.lesson-row .lib-count')) === '2' && /^Best \d+ KPM$/.test(await page.textContent('.lesson-row .lib-best')) && await page.$('.lesson-row .stars'), 'the lesson shows stars, best speed and how many times');
    for (const [name, kind] of [['Phrases', 'phrases'], ['Letters from phrases', 'letters'], ['All symbols', 'symbols']]) {
      await go(page, '#practice'); await go(page, '#learn'); await page.waitForSelector('.modes');
      const card = `.modes .drill:has(h3:text-is("${name}"))`;
      await page.click(card + ' .btn'); await page.waitForSelector('.tt-inner');
      const line = await chars(page);
      ok(line.length > 200 && line.length <= 320, name + ': ' + line.slice(0, 60));
      await typeAll(page);
      ok(await page.$('.res-record'), name + ' has a record');
      await page.click('.result .btn.primary'); await page.waitForSelector('.tt-inner');
      ok((await chars(page)) !== line, name + ': the next line is new');
      await page.keyboard.press('Escape'); await page.waitForSelector('.modes');
      ok((await page.textContent(card + ' .lib-count')) === '1' && await page.$(card + '.done-today'), name + ' counted and done today');
    }
    {
      // results of the old course are deleted, everything else stays
      const s3 = await state(page);
      s3.lessons['home-row'] = { ex: { 0: { s: 3, w: 30, a: 99 } } }; s3.lessons['ua-numbers'] = { ex: { 0: { s: 3, w: 30, a: 99 } } };
      const n = s3.history.length;
      await page.evaluate(s => window.wasmBindings.ttSetState(s), JSON.stringify(s3));
      await page.evaluate(() => window.wasmBindings.ttDebug('save')); await page.waitForTimeout(500);
      await page.reload(); await page.waitForFunction(() => window.__ttReady === true); await page.waitForTimeout(400);
      const s4 = await state(page);
      ok(!s4.lessons['home-row'] && !s4.lessons['ua-numbers'] && s4.lessons['st-home'] && s4.history.length === n, 'old lesson results are deleted, history and new results stay');
    }
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('3. Drills, timer, done today');
  {
    const { ctx, page } = await newPage();
    await page.click('.drill:has-text("Common English words") button:has-text("Start")'); await page.waitForSelector('.tt-inner');
    ok((await chars(page)).split(' ').length === 18, 'untimed drill: 18 words');
    await typeAll(page);
    await page.click('.result .btn >> text=Back to Practice'); await page.waitForSelector('.drills');
    ok(await page.$('.drill.done-today:has-text("Common English words")'), 'drill done today is marked');
    await page.click('.drill:has-text("Common English words") button:has-text("Start")'); await page.waitForSelector('.tt-inner');
    const before = await chars(page);
    await typeAll(page); await page.keyboard.press('Enter'); await page.waitForSelector('.tt-inner');
    ok((await chars(page)) !== before, 'Enter: the next drill starts at once');
    await page.keyboard.press('Escape'); await page.waitForSelector('.drills');
    await page.click('.timer-btn'); await page.click('#menu-pop-timer .len-opt >> text=1 min');
    ok((await page.textContent('.timer-btn')).includes('1 min'), 'timer set from the top bar');
    // half-minute steps
    const val = () => page.textContent('#menu-pop-timer .step-val');
    await page.click('.timer-btn');
    await page.click('#menu-pop-timer .step-btn[aria-label="30 seconds more"]');
    ok(await val() === '1:30 min' && await page.isVisible('#menu-pop-timer'), '+ adds 30 seconds and the menu stays open');
    await page.keyboard.press('ArrowRight');
    ok(await val() === '2 min', 'the right arrow key adds 30 seconds too');
    await page.click('#menu-pop-timer .step-btn[aria-label="30 seconds less"]');
    await page.click('h1');
    ok((await state(page)).settings.drillTime === 90 && (await page.textContent('.timer-btn')).includes('1:30 min') && (await page.textContent('.view')).includes('1:30 min'), '1:30 is saved when the menu closes');
    await page.click('.timer-btn');
    for (let i = 0; i < 4; i++) await page.click('#menu-pop-timer .step-btn[aria-label="30 seconds less"]');
    ok(await val() === 'Off', 'the smallest step is Off');
    await page.click('#menu-pop-timer .step-btn[aria-label="30 seconds more"]');
    ok(await val() === '0:30 min', 'then half a minute');
    await page.click('.drill:has-text("Common English words") button:has-text("Start")'); await page.waitForSelector('.tt-inner');
    ok((await page.textContent('.view')).includes('Timer 0:30 min'), 'Start right after the steps uses the new time');
    await go(page, '#learn'); await go(page, '#practice'); await page.waitForSelector('.drills');
    await page.click('.timer-btn'); await page.click('#menu-pop-timer .len-opt >> text=1 min');
    await page.click('.hand-card .btn >> text=Both hands'); await page.waitForSelector('.tt-inner');
    const w = (await chars(page)).split(' ');
    const L = (x) => /^[qwertasdfgzxcvb]+$/.test(x), R = (x) => /^[yuiophjklnm]+$/.test(x);
    ok(w.length > 50 && w.every((x, i) => i % 2 === 0 ? L(x) : R(x)), 'Both hands: left word, right word; timed drill is long');
    ok((await page.textContent('.tt-stats')).includes('left'), 'timed drill counts down');
    await page.keyboard.type(w[0][0]);
    await page.waitForTimeout(1200);
    ok(await page.$('.today-chip.running'), 'stopwatch runs while typing');
    await page.click('.timer-btn'); await page.click('#menu-pop-timer .len-opt >> text=Off');
    await page.waitForTimeout(100);
    ok((await chars(page)).split(' ').length === 18, 'changing the timer in a drill restarts it');
    await go(page, '#lesson-2'); await page.waitForSelector('.lesson-grid');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
    ok(await page.$('.timer-btn.not-here'), 'timer does not apply to lesson exercises');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('4. Weak words');
  {
    const { ctx, page } = await newPage();
    await page.click('.ww-add');
    await page.fill('#ww-input', 'because, through 123 teacher');
    await page.click('.dialog .btn.primary');
    ok((await page.textContent('#toast')).includes('Skipped: 123'), 'non-letter words skipped');
    const list = await page.$$eval('.weak-words .ww', e => e.map(x => x.firstChild.textContent.trim()));
    ok(list.length === 3 && list.includes('through'), 'added words listed: ' + list.join(' '));
    await page.click('[aria-label="Remove through"]');
    ok(!(await page.$('[aria-label="Remove through"]')), 'remove a word with ×');
    await page.click('.drill:has-text("Your weak words") >> text=Start'); await page.waitForSelector('.tt-inner');
    const d = (await chars(page)).split(' ');
    ok(d.filter(x => x === 'because').length === 7 && d.filter(x => x === 'teacher').length === 7, 'every weak word 7 times');
    ok(d.every((x, i) => i === 0 || x !== d[i - 1]), 'never the same word twice in a row');
    ok(await page.isVisible('.ty-note >> text=Reset weak words'), 'reset button on the drill');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('5. Texts and static lessons');
  {
    const { ctx, page } = await newPage();
    const long = Array.from({ length: 30 }, (_, i) => 'This is sentence number ' + (i + 1) + ' of my long text.').join(' ');
    await page.click('text=Add a text');
    await page.fill('#te-title', 'Long story'); await page.fill('#te-body', long);
    await page.click('.editor .btn.primary');
    const row = '.my-texts .text-row:has-text("Long story")';
    ok((await page.textContent(row)).includes('3 parts'), 'a 270-word text has 3 parts');
    await page.click(row + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    ok((await page.textContent('.ty-head')).includes('Part 1 of 3'), 'part 1 of 3');
    await typeAll(page);
    ok((await page.textContent('.result')).includes('Continue now, or stop for today'), 'asks: continue or stop');
    await page.click('.result .btn >> text=Stop for today'); await page.waitForSelector('.drills');
    ok((await page.textContent(row)).includes('Continue part 2'), 'continues at part 2');
    ok(await page.$(row + '.done-today'), 'a part marks it done today');
    await page.click(row + ' .btn >> text=Reset progress');
    ok(!(await page.textContent(row)).includes('Continue part'), 'Reset progress starts from part 1');
    ok(await page.$$eval('#static-lessons .text-row', e => e.length) === 9, '9 built-in static lessons');
    await page.click('.lib-add');
    await page.fill('#le-title', 'Studio notes'); await page.fill('#le-body', 'Set the gain first, then check the levels.');
    await page.click('.lib-editor .btn.primary');
    ok((await page.textContent('#static-lessons')).includes('My lessons') && (await page.textContent('#static-lessons')).includes('Studio notes'), 'own static lesson added in My lessons');
    await page.click('#static-lessons .text-row:has-text("Studio notes") .btn.primary'); await page.waitForSelector('.tt-inner');
    await typeAll(page);
    await page.click('.result .btn >> text=Back to Practice'); await page.waitForSelector('#static-lessons');
    const nums = (t, q) => page.textContent(`#static-lessons .text-row:has-text("${t}") ${q}`);
    ok((await nums('Studio notes', '.lib-count')) === '1', 'only the number of times finished');
    ok(/^Best \d+ KPM$/.test(await nums('Studio notes', '.lib-best')) && (await nums('Studio notes', '.lib-best')) !== 'Best 0 KPM', 'best speed on the lesson: ' + await nums('Studio notes', '.lib-best'));
    ok((await nums('Pangrams', '.lib-best')) === 'Best – KPM' && (await nums('Pangrams', '.lib-count')) === '0', 'a lesson not typed yet: – and 0');
    {
      // a slower run never lowers the best speed
      const was = await nums('Studio notes', '.lib-best');
      await page.click('#static-lessons .text-row:has-text("Studio notes") .btn.primary'); await page.waitForSelector('.tt-inner');
      for (const c of await chars(page)) { await page.keyboard.type(c); await page.waitForTimeout(25); }
      await page.waitForSelector('.result:not([hidden])');
      await page.click('.result .btn >> text=Back to Practice'); await page.waitForSelector('#static-lessons');
      ok((await nums('Studio notes', '.lib-best')) === was && (await nums('Studio notes', '.lib-count')) === '2', 'the best speed stays after a slower run, the count goes up');
      // Enter: the next static lesson; after the last one the first
      await page.click('#static-lessons .text-row:has-text("Studio notes") .btn.primary'); await page.waitForSelector('.tt-inner');
      const old = await chars(page);
      await typeAll(page);
      const label = await page.textContent('.result .btn.primary');
      await page.keyboard.press('Enter'); await page.waitForSelector('.tt-inner');
      ok(/Next: /.test(label) && (await chars(page)) !== old, 'Enter: the next static lesson starts at once: ' + label);
      await page.keyboard.press('Escape'); await page.waitForSelector('#static-lessons');
      await page.click('.my-texts button:has-text("Add a text")');
      await page.fill('#te-title', 'Short one'); await page.fill('#te-body', 'A short text about nothing.');
      await page.click('.editor .btn.primary');
      await page.click('.my-texts .text-row:has-text("Short one") .btn.primary'); await page.waitForSelector('.tt-inner');
      await typeAll(page); await page.keyboard.press('Enter'); await page.waitForSelector('.tt-inner');
      ok((await page.textContent('.ty-head')).includes('Long story'), 'Enter: the next of my texts starts at once');
      await page.keyboard.press('Escape'); await page.waitForSelector('#static-lessons');
    }
    await page.click('[aria-label="Delete Studio notes"]'); await page.click('.dialog .btn.danger');
    ok(!(await page.textContent('#static-lessons')).includes('Studio notes'), 'own lesson deleted');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('6. Metronome, options, progress, backup');
  {
    const { ctx, page } = await newPage();
    await go(page, '#lesson-1'); await page.waitForSelector('.lesson-grid');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.metro-btn');
    await page.click('.metro-btn'); await page.click('#menu-pop-metro .len-opt >> text=150 KPM');
    ok((await page.textContent('.metro-btn')).includes('150 KPM'), 'metronome in keys per minute');
    await page.keyboard.type('f');
    await page.waitForTimeout(1000);
    const beats = await page.evaluate(() => window.wasmBindings.ttDebug('metroBeats'));
    ok(beats >= 3 && beats <= 5, 'one beat every 0.4 s at 150 KPM: ' + beats);
    await go(page, '#options'); await page.waitForSelector('.options');
    ok((await page.textContent('#sync-panel')).includes('browser'), 'sync panel explains the browser copy');
    await page.click('label[for="opt-theme-dark"]');
    ok(await page.evaluate(() => document.documentElement.classList.contains('force-dark')), 'theme switch');
    await page.selectOption('#opt-layout', 'cz');
    ok((await page.textContent('#toast')).includes('Czech'), 'layout changed');
    await go(page, '#lesson-13'); await page.waitForSelector('.lesson-grid');
    ok((await page.textContent('.lesson-intro')).includes('ě'), 'Czech number row lesson');
    // the Ukrainian layout: its own course, words and keyboard; English texts still work
    {
      const { ctx, page } = await newPage();
      // like a real Mac key: the character of the input source plus the physical key
      const press = (key, code, shiftKey = false) => page.evaluate(([key, code, shiftKey]) => document.dispatchEvent(new KeyboardEvent('keydown', { key, code, shiftKey, bubbles: true, cancelable: true })), [key, code, shiftKey]);
      await go(page, '#options'); await page.waitForSelector('.options');
      await page.selectOption('#opt-layout', 'ua');
      ok((await page.textContent('#toast')).includes('Ukrainian'), 'Ukrainian layout chosen');
      await page.keyboard.press('Escape');
      await go(page, '#practice'); await page.waitForSelector('.drills');
      ok((await page.textContent('.drills')).includes('Common Ukrainian words') && !(await page.textContent('.drills')).includes('English'), 'Ukrainian drills');
      ok((await page.textContent('#static-lessons')).includes('Everyday Ukrainian'), 'Ukrainian static lessons');
      await go(page, '#learn'); await page.waitForSelector('.lessons');
      ok(await page.$$eval('.lesson-row', r => r.length) === 16 && (await page.textContent('.lessons')).includes('Й, Ц, Щ and З'), 'Ukrainian course with 16 lessons');
      await go(page, '#lesson-1'); await page.waitForSelector('.lesson-grid');
      ok(await page.$$eval('.lesson-main .key.is-new', k => k.length) === 8, '8 new keys in lesson 1');
      await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
      ok(await page.waitForSelector('.key.next[data-code="KeyF"]', { timeout: 3000 }).catch(() => null), 'А is on the F key');
      ok(await page.$eval('.tt-text', e => e.scrollHeight <= e.clientHeight + 1), 'the typing line is not cut off');
      await press('f', 'KeyF');
      ok((await page.textContent('.layout-banner:not([hidden])')).includes('Switch it to Ukrainian'), 'says that the Mac still types English');
      await press('а', 'KeyF');
      ok(!(await page.isVisible('.layout-banner')), 'the message goes away with the first Ukrainian letter');
      for (const c of (await chars(page)).slice(1)) await press(c, '');
      await page.waitForSelector('.result:not([hidden])');
      const st = await state(page);
      ok(st.lessons['ua-st-home'] && !st.lessons['st-home'], 'Ukrainian lessons have their own progress');
      // the Mac's apostrophe ʼ counts as '
      await go(page, '#lesson-7'); await page.waitForSelector('.lesson-grid');
      await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
      const t = await chars(page);
      const at = t.indexOf("'");
      for (const c of t.slice(0, at)) await press(c, '');
      ok(await page.waitForSelector('.key.next[data-code="Backslash"]', { timeout: 3000 }).catch(() => null), 'the apostrophe key is lit');
      await press('\u02bc', 'Backslash');
      ok(await page.$$eval('.ch.done', e => e.length) === at + 1, 'the Mac apostrophe is accepted');
      for (const k of ['common', 'left', 'right', 'known']) {
        await go(page, '#learn'); await go(page, '#practice'); await page.waitForSelector('.drills');
        const sel = { common: '.drill:has-text("Common Ukrainian words") button:has-text("Start")', known: '.drill:has-text("Words with") button:has-text("Start")', left: 'button:has-text("Left hand")', right: 'button:has-text("Right hand")' }[k];
        await page.click(sel); await page.waitForSelector('.tt-inner');
        const d = await chars(page);
        ok(/^[а-яіїєґ' ]+$/.test(d) && d.split(' ').length >= 15, k + ' drill is Ukrainian: ' + d.slice(0, 50));
      }
      await go(page, '#learn'); await go(page, '#keys'); await page.waitForSelector('.pick');
      await page.click('.ideas .chip:has-text("Top row")');
      ok(await page.inputValue('#pick-input') === [...'йцукенгшщзхї'].sort().join(''), 'Choose keys: Ukrainian top row');
      // your own English text keeps the English keyboard
      const s2 = await state(page);
      s2.texts = { e1: { title: 'English one', body: 'Hello there, my friend.', updatedAt: 1 } };
      await page.evaluate(s => window.wasmBindings.ttSetState(s), JSON.stringify(s2));
      await go(page, '#practice'); await page.waitForSelector('.my-texts');
      await page.click('.my-texts .text-row .btn.primary'); await page.waitForSelector('.tt-inner');
      ok((await chars(page)) === 'Hello there, my friend.' && (await page.textContent('.key[data-code="KeyF"]')) === 'F', 'an English text shows the English keyboard');
      ok(page.errors.length === 0, 'no errors ' + page.errors.join(' | '));
      await ctx.close();
    }
    // restore a backup from the web version
    await go(page, '#options'); await page.waitForSelector('.options');
    await page.click('text=Restore a backup');
    const web = { app: 'type-and-talk', v: 1, state: { history: [{ id: 'web1', t: Date.now() - 5000, k: 'drill', r: 'common', title: 'From the web', w: 30, a: 98, c: 100, d: 60 }] }, texts: { tw: { title: 'Web text', body: 'Hello there.', updatedAt: 1 } } };
    await page.fill('.dialog textarea', JSON.stringify(web));
    await page.click('.dialog .btn.primary');
    ok((await page.textContent('#toast')).includes('Backup restored'), 'web backup restored');
    await go(page, '#progress'); await page.waitForSelector('.progress');
    ok((await page.textContent('.progress')).includes('From the web') && (await page.textContent('.progress')).includes('keys per minute'), 'progress shows the restored history in KPM');
    ok(await page.$('.chart-svg') && await page.$('.kb.heatmap'), 'charts and heat map');
    await go(page, '#practice'); await page.waitForSelector('.my-texts');
    ok((await page.textContent('.my-texts')).includes('Web text'), 'restored text listed');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('Training day: 6:00 to 5:59');
  {
    const at = (h) => new Date('2026-12-22T' + h + '+01:00').getTime();
    const hist = (id, t) => ({ id, t, k: 'drill', r: id, title: id, w: 30, a: 98, c: 100, d: 60 });
    const { ctx, page } = await newPage(null, '2026-12-22T01:30:00+01:00');
    await page.click('.drill:has-text("Common English words") button:has-text("Start")'); await page.waitForSelector('.tt-inner');
    await page.keyboard.type('a'); await page.clock.runFor(3000);
    await typeAll(page);
    const days = Object.values((await state(page)).dailyByDev || {}).flatMap(m => Object.keys(m));
    ok(days.length === 1 && days[0] === '2026-12-21', 'typing at 1:30 at night counts for the day before: ' + days);
    await ctx.close();
    const two = await newPage(null, '2026-12-22T05:59:50+01:00');
    const marks = () => two.page.$$eval('.drill.done-today', e => e.map(x => x.textContent).join('|'));
    await two.page.evaluate(s => window.wasmBindings.ttSetState(s), JSON.stringify({ history: [hist('common', at('05:59:00'))], dailyByDev: { x: { '2026-12-21': 65 } } }));
    await go(two.page, '#learn'); await go(two.page, '#practice'); await two.page.clock.runFor(1000);
    ok((await marks()).includes('Common English words') && (await two.page.textContent('.today-time')) === '1:05', '5:59 still belongs to the evening before');
    await two.page.clock.runFor(12000);
    ok(await marks() === '' && (await two.page.textContent('.today-time')) === '0:00', 'at 6:00 a new training day starts, also in an open app');
    await two.page.evaluate(s => window.wasmBindings.ttSetState(s), JSON.stringify({ history: [hist('common', at('06:00:00'))] }));
    await go(two.page, '#learn'); await go(two.page, '#practice'); await two.page.clock.runFor(1000);
    ok((await marks()).includes('Common English words'), 'a result at 6:00:00 is in the new day');
    ok(two.page.errors.length === 0, 'no errors ' + two.page.errors.join(' | '));
    await two.ctx.close();
  }

  console.log('Own background images');
  {
    const { ctx, page } = await newPage();
    const png = Buffer.from(await page.evaluate(() => { const c = document.createElement('canvas'); c.width = 3000; c.height = 1500; const g = c.getContext('2d'); g.fillStyle = '#c40'; g.fillRect(0, 0, 3000, 1500); return c.toDataURL('image/png').split(',')[1]; }), 'base64');
    const bg = () => page.$eval('#page-bg', e => e.style.backgroundImage);
    await page.click('#opt-btn'); await page.waitForSelector('#bg-panel');
    ok(await page.$('#bg-dots.on') && !await page.$('.has-bg'), 'the dots are standard');
    await page.setInputFiles('#bg-file', { name: 'wall.png', mimeType: 'image/png', buffer: png });
    await page.waitForSelector('.bg-item .bg-tile.on');
    ok((await bg()).startsWith('url("data:image/jpeg') && await page.$('.has-bg') && await page.isVisible('#page-bg'), 'your image is behind the page');
    ok(await page.evaluate(async () => { const i = new Image(); i.src = document.querySelector('#page-bg').style.backgroundImage.slice(5, -2); await i.decode(); return i.naturalWidth === 2560 && i.naturalHeight === 1280; }), 'a big image is made smaller');
    await page.click('label:has(#opt-bgstrength-strong)');
    ok(await page.$eval('#page-bg', e => e.style.getPropertyValue('--cover')) === '42%', 'image strength');
    await page.setInputFiles('#bg-file', { name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('hello') });
    await page.waitForFunction(() => document.querySelector('#toast').textContent.includes('notes.txt'));
    ok(await page.$$eval('.bg-item', e => e.length) === 1, 'a file that is not an image is refused');
    ok(!JSON.stringify(await state(page)).includes('data:image'), 'images are not in the synced progress');
    await page.waitForTimeout(300); await page.reload(); await page.waitForFunction(() => window.__ttReady === true); await page.waitForSelector('.has-bg');
    ok((await bg()).startsWith('url("data:image/jpeg'), 'the image is still there after a restart');
    await page.click('#opt-btn'); await page.waitForSelector('.bg-item');
    await page.click('#bg-dots'); ok(!await page.$('.has-bg') && await page.$('.bg-item'), 'back to the dots, the image stays in the list');
    await page.click('.bg-item .bg-tile'); await page.click('.bg-x');
    ok(!await page.$('.has-bg') && !await page.$('.bg-item'), 'a removed image is gone');
    await page.waitForTimeout(200); await page.reload(); await page.waitForFunction(() => window.__ttReady === true); await page.waitForTimeout(200);
    ok(!await page.$('.has-bg'), 'also after a restart');
    ok(page.errors.length === 0, 'no errors ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('Card color, typing in the middle');
  {
    const { ctx, page } = await newPage();
    const card = () => page.$eval('.drill', e => { const s = getComputedStyle(e); return { bg: s.backgroundColor, ink: s.color }; });
    const standard = await card();
    await page.click('#opt-btn'); await page.waitForSelector('#cards-panel');
    await page.click('.sw[aria-label="Navy"]');
    let c = await card();
    ok(/22, 38, 61/.test(c.bg) && c.ink === 'rgb(246, 217, 198)', 'navy cards get light letters: ' + JSON.stringify(c));
    const bar = await page.$eval('.top', e => { const s = getComputedStyle(e); return { bg: s.backgroundColor, ink: s.color }; });
    ok(/0\.086\d* 0\.149\d* 0\.239\d* \/ 0\.9/.test(bar.bg) && bar.ink === 'rgb(246, 217, 198)', 'the top bar takes the same color: ' + JSON.stringify(bar));
    await page.$eval('#card-clear', e => { e.value = 40; e.dispatchEvent(new Event('input')); });
    ok((await card()).bg === 'rgba(22, 38, 61, 0.6)', 'transparency 40%');
    await page.$eval('#card-clear', e => { e.value = 0; e.dispatchEvent(new Event('input')); });
    const top = () => page.$eval('.top', e => getComputedStyle(e).backgroundColor);
    const top0 = await top();
    await page.$eval('#top-clear', e => { e.value = 60; e.dispatchEvent(new Event('input')); });
    ok(/0\.9\)/.test(top0) && /0\.4\)/.test(await top()), 'top bar transparency 10% -> 60%: ' + await top());
    await page.$eval('#card-color', e => { e.value = '#ffee88'; e.dispatchEvent(new Event('input')); e.dispatchEvent(new Event('change')); });
    c = await card();
    ok(/255, 238, 136/.test(c.bg) && c.ink === 'rgb(34, 57, 47)' && await page.$('.sw-own.on'), 'any color: a light card gets dark letters');
    const low = await page.evaluate(() => {
      const lum = m => { const f = v => (v /= 255) <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; return .2126 * f(m[0]) + .7152 * f(m[1]) + .0722 * f(m[2]); };
      const num = t => t.match(/[\d.]+/g).map(Number);
      let low = 99;
      for (const v of ['#808080', '#ff0000', '#00aa55', '#3366ff', '#ff9900', '#777700', '#aa66cc']) {
        const i = document.querySelector('#card-color'); i.value = v; i.dispatchEvent(new Event('input'));
        const s = getComputedStyle(document.querySelector('.drill')); const [x, y] = [lum(num(s.backgroundColor)), lum(num(s.color))];
        low = Math.min(low, (Math.max(x, y) + .05) / (Math.min(x, y) + .05));
      }
      return low;
    });
    ok(low >= 4.3, 'letters can be read on every color, lowest contrast ' + low.toFixed(1));
    await page.click('.sw[aria-label="Plum"]');
    await page.reload(); await page.waitForFunction(() => window.__ttReady === true); await page.waitForSelector('.drill');
    ok(/53, 32, 58/.test((await card()).bg), 'the color is still there after a restart');
    await page.click('#opt-btn'); await page.click('#card-standard'); await page.keyboard.press('Escape');
    ok(await page.$eval('.top', e => getComputedStyle(e).backgroundColor.startsWith('oklab')), 'Standard: the top bar goes back too');
    ok(JSON.stringify(await card()) === JSON.stringify(standard), 'back to the standard color');
    const off = () => page.evaluate(() => { const r = document.querySelector('.tt-text').getBoundingClientRect(); return Math.abs(r.top + r.height / 2 - innerHeight / 2); });
    await go(page, '#lesson-1'); await page.waitForSelector('.lesson-grid');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner'); await page.waitForTimeout(700);
    ok(await off() <= 2, 'the typing row is in the middle of the window');
    ok(await page.$eval('.kb', e => e.getBoundingClientRect().bottom <= innerHeight), 'the keyboard fits below it');
    await page.setViewportSize({ width: 1100, height: 760 }); await page.waitForTimeout(150);
    ok(await off() <= 2 && await page.$eval('.kb', e => e.getBoundingClientRect().bottom <= innerHeight), 'also after the window gets smaller');
    await page.mouse.move(550, 600); await page.waitForTimeout(300);
    const f = (q) => page.$eval(q, e => getComputedStyle(e).filter);
    ok(/blur.*brightness\(0\.5\)/.test(await f('#page-bg')) && /blur.*brightness\(0\.5\)/.test(await f('.top')), 'background and top bar are blurred and 50% darker');
    await page.hover('.top'); await page.waitForTimeout(350);
    ok(!/blur\([1-9]/.test(await f('.top')), 'the top bar is clear under the mouse');
    await page.click('.nav-link[data-nav="practice"]'); await page.waitForSelector('.drills');
    ok(!await page.$('.focus-typing'), 'normal again after the exercise');
    ok(page.errors.length === 0, 'no errors ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('8. Reset today');
  {
    const { ctx, page } = await newPage();
    const old = Date.now() - 3 * 86400e3;
    // an older result, then one drill today
    await page.evaluate(t => window.wasmBindings.ttSetState(JSON.stringify({ history: [{ id: 'old1', t, k: 'drill', r: 'common', title: 'Old drill', w: 40, a: 97, c: 200, d: 90 }] })), old);
    await page.click('.drill:has-text("Common English words") button:has-text("Start")'); await page.waitForSelector('.tt-inner');
    await page.waitForTimeout(1100);
    await typeAll(page);
    await page.click('.result .btn >> text=Back to Practice'); await page.waitForSelector('.drills');
    ok(await page.$('.drill.done-today:has-text("Common English words")'), 'done today before the reset');
    const secsToday = (st) => Object.values(st.dailyByDev || {}).reduce((n, m) => n + (m[Object.keys(m).sort().pop()] || 0), 0);
    ok(secsToday(await state(page)) > 0, 'today’s time counted');
    await go(page, '#progress'); await page.waitForSelector('#reset-today');
    await page.click('#reset-today');
    ok((await page.textContent('.dialog')).includes('all your devices'), 'asks first and says it applies on all devices');
    await page.click('.dialog .btn.danger');
    await page.waitForTimeout(150);
    const st = await state(page);
    ok(st.history.length === 1 && st.history[0].id === 'old1', 'today’s results removed, older ones kept');
    ok(Object.keys(st.dayResets || {}).length === 1, 'the reset is saved for sync');
    ok((await page.textContent('.today-time')) === '0:00', 'today’s time shows 0:00');
    ok((await page.textContent('.progress')).includes('Old drill'), 'Progress still shows the older result');
    await go(page, '#practice'); await page.waitForSelector('.drills');
    ok(!(await page.$('.drill.done-today')), 'no Done today marks');
    await go(page, '#options'); await page.waitForSelector('.options');
    await page.click('.options .btn >> text=Reset today');
    ok((await page.textContent('#toast')).includes('Nothing to reset'), 'nothing to reset after a reset');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('9. App size');
  {
    const { ctx, page } = await newPage();
    const zoom = () => page.evaluate(() => document.documentElement.style.zoom || '1');
    await page.click('#opt-btn'); await page.waitForSelector('.opt-pop-head .zoom-ctl');
    ok(!(await page.$('.options legend:text-is("App size")')), 'App size is not a card any more');
    ok((await page.textContent('#zoom-val')) === '100%', '100% by default, in the Options header');
    await page.click('#zoom-in'); await page.click('#zoom-in');
    ok(await zoom() === '1.25' && (await page.textContent('#zoom-val')) === '125%', '+ makes the whole app bigger');
    await page.click('#zoom-out');
    ok(await zoom() === '1.1', '− makes it smaller');
    await page.click('#zoom-val');
    ok(await zoom() === '1', 'clicking the number goes back to 100%');
    for (let i = 0; i < 8; i++) await page.click('#zoom-out', { force: true });
    ok(await page.$eval('#zoom-out', b => b.disabled) && await zoom() === '0.8', 'stops at 80%');
    await page.click('#zoom-val');
    await page.keyboard.press('Control+Equal');
    ok(await zoom() === '1.1' && (await page.textContent('#zoom-val')) === '110%', 'Ctrl/⌘ + works too and updates the number');
    ok((await page.textContent('#toast')).includes('110%'), 'says the new size');
    await page.keyboard.press('Control+0');
    ok(await zoom() === '1', 'Ctrl/⌘ 0 goes back to normal size');
    await page.click('#zoom-in'); await page.click('#zoom-in');
    await page.reload(); await page.waitForFunction(() => window.__ttReady === true);
    ok(await zoom() === '1.25', 'the size is remembered');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }
  {
    // no round radio buttons anywhere: choices are pills
    const { ctx, page } = await newPage();
    await page.click('#opt-btn'); await page.waitForSelector('.opt-pop .options');
    const vis = await page.$$eval('input[type=radio]', l => l.filter(i => { const r = i.getBoundingClientRect(); return getComputedStyle(i).opacity !== '0' && r.width > 2; }).length);
    const n = await page.$$eval('input[type=radio]', l => l.length);
    ok(n > 5 && vis === 0, 'no round radio buttons in Options (' + n + ' choices are pills)');
    const picked = await page.$eval('label[for="opt-theme-auto"] span', e => getComputedStyle(e).backgroundColor);
    const other = await page.$eval('label[for="opt-theme-dark"] span', e => getComputedStyle(e).backgroundColor);
    ok(picked !== other, 'the chosen pill looks different');
    await page.click('label[for="opt-theme-dark"]');
    ok(await page.evaluate(() => document.documentElement.classList.contains('force-dark')), 'a pill can be picked');
    await page.keyboard.press('Escape');
    await go(page, '#keys'); await page.waitForSelector('#pick-only');
    ok(await page.$eval('#pick-only', i => getComputedStyle(i).opacity) === '0', 'Choose keys uses pills too');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('10. Options popup');
  {
    const { ctx, page } = await newPage();
    ok(!(await page.$('.nav-link[data-nav="options"]')), 'Options is no longer a tab');
    const gear = await page.$('#opt-btn');
    const box = await gear.boundingBox();
    ok(box && box.x > 1000 && box.y < 60, 'gear button in the top-right corner');
    await page.click('#opt-btn'); await page.waitForSelector('.opt-pop .options');
    const blur = await page.$eval('.opt-overlay', e => getComputedStyle(e).backdropFilter || getComputedStyle(e).webkitBackdropFilter);
    ok(/blur/.test(blur), 'the page behind is blurred: ' + blur);
    const pb = await page.$eval('.opt-pop', e => e.getBoundingClientRect().toJSON());
    ok(pb.right > 1170 && pb.top < 30, 'the popup sits in the top-right corner');
    ok(await page.isVisible('.drills'), 'the page stays behind the popup');
    ok(await page.$eval('#opt-btn', e => e.getAttribute('aria-expanded')) === 'true', 'gear says it is open');
    await page.keyboard.press('Escape');
    ok(!(await page.$('.opt-overlay')), 'Esc closes it');
    await page.click('#opt-btn'); await page.waitForSelector('.opt-pop');
    await page.mouse.click(200, 500);
    ok(!(await page.$('.opt-overlay')), 'a click on the blurred page closes it');
    // a setting changed in the popup shows on the page after closing
    ok(await page.isVisible('.drills'), 'practice page');
    await page.click('#opt-btn'); await page.waitForSelector('.opt-pop');
    await page.click('#opt-close');
    ok(!(await page.$('.opt-overlay')), 'the × button closes it');
    // during an exercise: keys do not reach the exercise while Options is open
    await page.click('.drill:has-text("Common English words") button:has-text("Start")'); await page.waitForSelector('.tt-inner');
    const first = (await chars(page))[0];
    await page.click('#opt-btn'); await page.waitForSelector('.opt-pop');
    await page.keyboard.type(first);
    ok(!(await page.$('.ch.done')), 'typing while Options is open does not type in the exercise');
    await page.keyboard.press('Escape');
    await page.keyboard.type(first);
    ok(await page.$('.ch.done'), 'after closing, typing works again');
    // old #options links open the popup over the current page
    await go(page, '#progress'); await page.waitForSelector('.progress');
    await go(page, '#options'); await page.waitForSelector('.opt-pop');
    ok(await page.isVisible('.progress') && (await page.evaluate(() => location.hash)) === '#progress', '#options opens the popup over the page you were on');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('7. Updates (with a stand-in for the Mac app)');
  {
    // a fake Tauri bridge: records every command, answers like the Mac app does
    const fake = () => {
      window.__calls = [];
      const answers = {
        load: { state: '', device: 'mac1', sync: { app: true, enabled: true, available: true, folder: '~/iCloud/Typing Coach', devices: 0, lastSync: 0, error: '' } },
        save: { app: true, enabled: true, available: true, folder: '', devices: 0, lastSync: Date.now(), error: '' },
        check_update: { version: '2.0.0', current: 'aaa111', built: '2026-12-20T10:00:00Z', latest: 'bbb222', published: '2026-12-21T09:30:00Z', url: 'https://github.com/I-vertalyot/Typing_Coach/releases/download/mac-latest/Typing-Coach.dmg', newer: true, error: '' },
        install_update: 'manual:not-installed',
      };
      window.__TAURI__ = {
        core: { invoke: async (cmd, args) => { window.__calls.push([cmd, args || null]); return answers[cmd] ?? null; } },
        event: { listen: async () => () => {} },
      };
    };
    const { ctx, page } = await newPage(fake);
    ok(!(await page.$('.update-chip')), 'no update button before the check');
    await page.waitForSelector('.update-chip', { timeout: 8000 });
    ok(true, 'the app checks for updates by itself after it opens');
    await page.click('.update-chip'); await page.waitForSelector('#update-panel');
    ok((await page.textContent('#update-panel')).includes('A new version is ready'), 'Options: a new version is ready');
    ok((await page.textContent('#update-panel')).includes('This version: 2.0.0'), 'shows this version');
    ok(await page.isChecked('#opt-checkUpdates'), 'automatic check is on by default');
    await page.click('label[for="opt-checkUpdates"]');
    ok(!(await page.isChecked('#opt-checkUpdates')), 'automatic check can be turned off');
    await page.click('label[for="opt-checkUpdates"]');
    // make a change so a save is waiting, then install
    await page.click('label[for="opt-theme-dark"]');
    await page.click('#update-install');
    await page.waitForSelector('#update-panel :text("drag the new Typing Coach")');
    const calls = await page.evaluate(() => window.__calls.map(c => c[0]));
    const iSave = calls.lastIndexOf('save'), iInst = calls.indexOf('install_update');
    ok(iInst > 0 && iSave >= 0 && iSave < iInst, 'progress is saved before the update installs');
    ok((await page.evaluate(() => window.__calls.find(c => c[0] === 'install_update')[1].url)).endsWith('Typing-Coach.dmg'), 'installs the DMG from GitHub');
    ok((await page.textContent('#update-panel')).includes('isn’t in your Applications folder'), 'explains why it has to be installed by hand');
    // up to date
    await page.evaluate(() => { const inv = window.__TAURI__.core.invoke; window.__TAURI__.core.invoke = async (cmd, a) => cmd === 'check_update' ? { version: '2.0.0', current: 'bbb222', built: '', latest: 'bbb222', published: '', url: 'x', newer: false, error: '' } : inv(cmd, a); });
    await page.click('#update-check');
    await page.waitForSelector('#update-panel :text("You have the newest version")');
    ok(!(await page.$('.update-chip')), 'no update button when up to date');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }
  {
    const { ctx, page } = await newPage();
    await page.evaluate(() => { location.hash = '#options'; }); await page.waitForSelector('#update-panel');
    ok((await page.textContent('#update-panel')).includes('Updates are for the Typing Coach app for Mac'), 'in a browser: updates explained, no button');
    await ctx.close();
  }

  await browser.close();
  srv.close();
  console.log(failed ? '\n' + failed + ' FAILED' : '\nALL RUST UI CHECKS PASSED');
  process.exit(failed ? 1 : 0);
}
main().catch(async e => {
  console.error(e);
  if (lastPage) {
    console.error('page errors:', lastPage.errors.join(' | ') || 'none');
    try { console.error('toast:', await lastPage.textContent('#toast')); console.error('hash:', await lastPage.evaluate(() => location.hash)); } catch (_) {}
  }
  process.exit(1);
});
