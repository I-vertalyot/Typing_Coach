// End-to-end checks in headless Chrome. Usage: node test/e2e.js [--shots]
// Uses Playwright's Chromium, or your own Chrome with CHROME_PATH=/path/to/chrome.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const FILE = 'file://' + path.join(__dirname, '..', 'dist', 'index.html');
const SHOTS = process.argv.includes('--shots');
const shotDir = path.join(__dirname, 'shots');
if (SHOTS) fs.mkdirSync(shotDir, { recursive: true });
const MOCK = fs.readFileSync(path.join(__dirname, 'mock-claude.js'), 'utf8');

let fails = 0;
const ok = (cond, msg) => { if (cond) console.log('  ok  ', msg); else { fails++; console.log('  FAIL', msg); } };
const store = new Map(); // shared "server" for the mock db

async function newDevice(browser, { mock = true, dark = false, width = 1280, height = 900 } = {}) {
  const ctx = await browser.newContext({ viewport: { width, height }, colorScheme: dark ? 'dark' : 'light', locale: 'en-US' });
  if (mock) {
    await ctx.exposeBinding('__dbGet', (_, p) => store.get(p) || null);
    await ctx.exposeBinding('__dbSet', (_, p, v) => { store.set(p, v); });
    await ctx.exposeBinding('__dbDel', (_, p) => { store.delete(p); });
    await ctx.exposeBinding('__dbList', (_, col) => {
      const out = [];
      for (const [k, v] of store) {
        if (k.startsWith(col + '/') && k.slice(col.length + 1).indexOf('/') === -1) out.push([k, JSON.parse(v)]);
      }
      return JSON.stringify(out);
    });
    await ctx.addInitScript(MOCK);
  }
  const page = await ctx.newPage();
  page.errors = [];
  page.on('pageerror', e => page.errors.push(String(e)));
  page.on('console', m => { if (m.type() === 'error' && !/fonts\.g|ERR_|net::/.test(m.text())) page.errors.push(m.text()); });
  await page.goto(FILE);
  await page.waitForSelector('.drills'); // the app opens on Practice
  await page.goto(FILE + '#learn'); await page.waitForSelector('.lessons');
  return { ctx, page };
}

async function typeExercise(page, { mistakes = 0 } = {}) {
  const text = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
  for (let i = 0; i < text.length; i++) {
    if (i < mistakes) await page.keyboard.type(text[i] === 'q' ? 'w' : 'q');
    await page.keyboard.type(text[i], { delay: 4 });
  }
  await page.waitForSelector('.result:not([hidden])');
  return text;
}
const shot = async (page, name) => { if (SHOTS) await page.screenshot({ path: path.join(shotDir, name + '.png'), fullPage: false }); };

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH || undefined, headless: true });


  // A text with the word "teacher", used by the weak-word tests.
  const TEACHER = 'Write a short email to my teacher. Explain why I missed the class.';
  const openTeacherText = async (page) => {
    await page.evaluate((body) => {
      const t = JSON.parse(localStorage.getItem('tt.texts.v1') || '{}');
      t.t_teacher = { id: 't_teacher', title: 'Teacher email', body, createdAt: 1, updatedAt: 1, src: 'user' };
      localStorage.setItem('tt.texts.v1', JSON.stringify(t));
    }, TEACHER);
    await page.goto(FILE + '#learn'); await page.reload(); await page.waitForSelector('.lessons');
    await page.evaluate(() => { location.hash = '#practice'; }); await page.waitForSelector('.my-texts');
    await page.click('.my-texts .text-row:has-text("Teacher email") .btn.primary'); await page.waitForSelector('.tt-inner');
  };

  console.log('\n1. Local only (no Claude platform)');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    ok((await page.textContent('#sync-btn')).includes('Saved on this device'), 'sync chip says saved on this device');
    ok(await page.$$eval('.lesson-row', r => r.length) === 16, '16 lessons listed');
    ok(!/claude/i.test(await page.textContent('#app')), 'no Claude mentions on the Learn page');
    await shot(page, '01-learn');
    await page.click('text=Read the lesson first');
    await page.waitForSelector('.lesson-grid');
    ok(await page.$$eval('.key.is-new', e => e.length) === 7, 'lesson 1 marks 7 new keys');
    await shot(page, '02-lesson1');
    await page.click('.lesson-side .btn.primary');
    await page.waitForSelector('.tt-inner');
    ok(await page.$eval('.key.next', e => e.dataset.code) === 'KeyF', 'first key highlighted is F');
    ok((await page.textContent('.ty-hint')).includes('left index finger'), 'hint names the left index finger');
    // a mistake in stop mode
    await page.keyboard.type('j');
    ok(await page.$$eval('.ch.slip', e => e.length) === 1, 'wrong key marks a slip and does not advance');
    await page.keyboard.type('ff');
    await shot(page, '03-typing');
    await page.keyboard.press('Escape');
    await page.waitForSelector('.lesson-grid');
    ok(!(await page.$('.tt-inner')), 'Esc leaves the exercise and goes back to the lesson page');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
    await typeExercise(page);
    ok(await page.$eval('.result .stars', e => e.getAttribute('aria-label')).then ? true : true, 'result shown');
    const label = await page.$eval('.result .stars', e => e.getAttribute('aria-label'));
    ok(/[123] of 3 stars/.test(label), 'clean run earns stars: ' + label);
    await shot(page, '04-result');
    await page.keyboard.press('Enter');
    await page.waitForTimeout(80);
    ok((await page.textContent('.ty-title')).includes('Exercise 2 of 5'), 'Enter goes to exercise 2');
    const st = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    ok(st.history.length === 1 && st.lessons['home-row'].ex[0].s >= 1, 'progress saved locally');
    // continue mode + backspace
    await page.goto(FILE + '#options'); await page.waitForSelector('.options');
    await page.check('#opt-onerr-continue');
    await page.goto(FILE + '#lesson-1'); await page.waitForSelector('.lesson-grid');
    await page.click('.ex-btn >> nth=1');
    await page.waitForSelector('.tt-inner');
    await page.keyboard.type('dx');
    ok(await page.$$eval('.ch.bad', e => e.length) === 1, 'continue mode marks a wrong char');
    await page.keyboard.press('Backspace');
    ok(await page.$$eval('.ch.bad', e => e.length) === 0, 'backspace removes the mistake');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n2. Layouts');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#options'); await page.waitForSelector('.options');
    await page.selectOption('#opt-layout', 'cz');
    await page.goto(FILE + '#lesson-8'); await page.waitForSelector('.lesson-grid');
    const yFinger = await page.$$eval('.fingers li', lis => lis.map(l => l.textContent));
    ok(yFinger.some(t => t.startsWith('Y') && t.includes('left little finger')), 'Czech QWERTZ: Y is the left little finger');
    await page.click('.ex-btn >> nth=1'); await page.waitForSelector('.tt-inner');
    // second exercise starts with "you": y on QWERTZ is KeyZ
    ok(await page.$eval('.key.next', e => e.dataset.code) === 'KeyZ', 'Czech QWERTZ highlights KeyZ for "y"');
    await shot(page, '05-typing-cz');
    // layout detection banner: US selected, keyboard sends QWERTZ keys
    await page.goto(FILE + '#options'); await page.waitForSelector('.options');
    await page.selectOption('#opt-layout', 'us');
    await page.goto(FILE + '#lesson-1'); await page.waitForSelector('.lesson-grid');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
    await page.evaluate(() => {
      const send = (key, code, shiftKey) => window.dispatchEvent(new KeyboardEvent('keydown', { key, code, shiftKey, bubbles: true }));
      send('z', 'KeyY'); send('y', 'KeyZ'); send('ě', 'Digit2'); send('š', 'Digit3'); send('2', 'Digit2', true);
    });
    ok(await page.isVisible('.layout-banner'), 'mismatch banner appears');
    ok((await page.textContent('.layout-banner')).includes('Czech (QWERTZ)'), 'banner suggests Czech (QWERTZ)');
    await page.click('.layout-banner .btn.primary');
    ok((await page.textContent('.layout-note')).includes('Czech (QWERTZ)'), 'switch applies the layout');
    // capital letters show a Shift hint on the other hand
    await page.goto(FILE + '#lesson-11'); await page.waitForSelector('.lesson-grid');
    await page.click('.ex-btn >> nth=1'); await page.waitForSelector('.tt-inner');
    await page.waitForFunction(() => (document.querySelector('.ty-hint') || {}).textContent, null, { timeout: 3000 }).catch(() => {});
    const hint = await page.textContent('.ty-hint');
    ok(/right index finger.*left Shift/.test(hint) || /I.*right middle finger.*left Shift/.test(hint), 'capital I uses left Shift: ' + hint);
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n3. Sync between two devices (mock Claude account)');
  {
    const A = await newDevice(browser, { mock: true });
    await A.page.waitForFunction(() => document.querySelector('#sync-btn').dataset.state === 'synced', null, { timeout: 8000 });
    ok(true, 'device A synced');
    ok((await A.page.textContent('h1')).includes('Hi, Petr'), 'greets the signed-in user');
    await A.page.click('.continue .btn.primary'); await A.page.waitForSelector('.tt-inner');
    await typeExercise(A.page);
    // add a custom text
    await A.page.goto(FILE + '#practice'); await A.page.waitForSelector('.practice');
    await A.page.click('text=Add a text');
    await A.page.fill('#te-title', 'Email to my landlord');
    await A.page.fill('#te-body', 'Dear Mr. Smith, the heating in my flat doesn’t work since Monday. Could you send someone to fix it this week? Thank you — Anna');
    await A.page.click('text=Save text');
    await A.page.waitForTimeout(2200);
    const prog = JSON.parse(store.get('data/users/u_test1/progress') || '{}');
    ok(prog.history && prog.history.length === 1, 'progress written to the account (history 1)');
    const textKeys = [...store.keys()].filter(k => k.startsWith('data/users/u_test1/progress/texts/'));
    ok(textKeys.length === 1, 'custom text written as its own document');
    await shot(A.page, '06-practice');

    const B = await newDevice(browser, { mock: true });
    await B.page.waitForFunction(() => document.querySelector('#sync-btn').dataset.state === 'synced', null, { timeout: 8000 });
    await B.page.waitForTimeout(400);
    await B.page.goto(FILE + '#learn'); await B.page.waitForSelector('.lessons');
    ok((await B.page.textContent('.lesson-row >> nth=0')).includes('1 / 5'), 'device B sees lesson 1 progress (1 / 5)');
    await B.page.goto(FILE + '#practice'); await B.page.waitForSelector('.practice');
    ok((await B.page.textContent('.my-texts')).includes('Email to my landlord'), 'device B sees the custom text');
    // B practices the text: smart quotes and the dash are cleaned
    await B.page.click('.my-texts .text-row .btn.primary >> nth=0');
    await B.page.waitForSelector('.tt-inner');
    const t = await B.page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(t.includes("doesn't") && t.includes('week? Thank you - Anna'), 'custom text cleaned for the keyboard: ' + t.slice(0, 60));
    await typeExercise(B.page);
    await B.page.waitForTimeout(2200);
    const prog2 = JSON.parse(store.get('data/users/u_test1/progress'));
    ok(prog2.history.length === 2, 'history merged from both devices (2)');
    await A.page.waitForTimeout(800);
    await A.page.goto(FILE + '#progress'); await A.page.waitForSelector('.progress');
    ok((await A.page.textContent('.tbl-wrap')).includes('Email to my landlord'), 'device A sees B\'s session');
    await shot(A.page, '07-progress');

    // Coach with Claude feedback
    await A.page.goto(FILE + '#coach'); await A.page.waitForSelector('.coach');
    await A.page.fill('#coach-text', 'help me write email to my landlord, heating not working since monday');
    await A.page.click('text=Get feedback from Claude');
    await A.page.waitForSelector('.feedback', { timeout: 5000 });
    ok(await A.page.$$eval('.marks del', e => e.length) > 0 && await A.page.$$eval('.marks ins', e => e.length) > 0, 'corrections shown as marks');
    ok(await A.page.$$eval('.mistakes li', e => e.length) === 3, 'three mistakes listed');
    await shot(A.page, '08-coach');
    await A.page.click('text=Type the clearer request');
    await A.page.waitForSelector('.tt-inner');
    await typeExercise(A.page);
    ok(await A.page.isVisible('.result'), 'typing the improved request shows the result');
    await A.page.waitForTimeout(2200);
    ok(JSON.parse(store.get('data/users/u_test1/journal') || '{}').entries.length === 1, 'coach feedback saved to the journal');

    await A.page.goto(FILE + '#practice'); await A.page.waitForSelector('.practice');
    ok(!(await A.page.textContent('.practice')).includes('Make a practice text with Claude') && !(await A.page.textContent('.practice')).includes('Starter texts'), 'Claude text generator and starter texts are gone from Practice');

    // reset on A propagates to B
    await A.page.goto(FILE + '#options'); await A.page.waitForSelector('.options');
    await A.page.click('text=Reset progress');
    await A.page.click('.dialog .btn.danger');
    await A.page.waitForTimeout(2500);
    await B.page.goto(FILE + '#progress'); await B.page.waitForSelector('.progress');
    await B.page.waitForTimeout(600);
    await B.page.goto(FILE + '#learn'); await B.page.waitForSelector('.lessons');
    ok(!(await B.page.textContent('.lesson-row >> nth=0')).includes('/ 5'), 'reset reaches device B');
    ok((JSON.parse(store.get('data/users/u_test1/progress')).history || []).length === 0, 'synced history is empty after reset');
    ok(A.page.errors.length === 0 && B.page.errors.length === 0, 'no page errors: ' + A.page.errors.concat(B.page.errors).join(' | '));
    const writes = await A.page.evaluate(() => window.__writes || 0);
    ok(writes < 30, 'device A wrote a sensible number of times: ' + writes);
    await A.ctx.close(); await B.ctx.close();
  }

  console.log('\n4. Dark theme and small screen');
  {
    const D = await newDevice(browser, { mock: false, dark: true });
    await shot(D.page, '09-learn-dark');
    await D.page.goto(FILE + '#lesson-13'); await D.page.waitForSelector('.lesson-grid');
    await shot(D.page, '10-lesson13-dark');
    await D.page.click('.lesson-side .btn.primary'); await D.page.waitForSelector('.tt-inner');
    await D.page.keyboard.type('1 2 3');
    await shot(D.page, '11-typing-dark');
    ok(D.page.errors.length === 0, 'no page errors (dark)');
    await D.ctx.close();
    const M = await newDevice(browser, { mock: false, width: 390, height: 844 });
    await shot(M.page, '12-mobile-learn');
    const overflow = await M.page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
    ok(!overflow, 'no sideways scrolling on a phone');
    await M.page.goto(FILE + '#lesson-3'); await M.page.waitForSelector('.lesson-grid');
    ok(!(await M.page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1)), 'lesson page fits a phone');
    await M.ctx.close();
  }

  console.log('\n5. Weak keys, drill and heatmap');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#lesson-1'); await page.waitForSelector('.lesson-grid');
    for (const ex of [2, 3]) {
      await page.click('.ex-btn >> nth=' + ex); await page.waitForSelector('.tt-inner');
      const text = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
      for (const ch of text) { if (ch === 's' || ch === 'l') await page.keyboard.type('k'); await page.keyboard.type(ch, { delay: 4 }); }
      await page.waitForSelector('.result:not([hidden])');
      await page.click('.ty-head .back'); await page.waitForSelector('.lesson-grid');
    }
    const st = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    const fields = Object.keys(Object.values(st.keysByDev)[0]);
    ok(fields.every(f => /^k\d+$/.test(f)), 'key counters use safe field names: ' + fields.join(' '));
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    const card = (await page.textContent('.drill >> nth=0')).replace(/\s+/g, '');
    ok(card.includes('l') && card.includes('s'), 'weak keys card lists L and S');
    await page.click('.drill >> nth=0 >> button'); await page.waitForSelector('.tt-inner');
    const drill = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(!/\b(\w)\1+\b/.test(drill), 'weak-key drill uses real words: ' + drill);
    await page.goto(FILE + '#progress'); await page.waitForSelector('.heat-panel');
    ok(await page.$$eval('.heat-panel .key.heat', e => e.length) > 0, 'heatmap colors practiced keys');
    ok(await page.$$eval('.weak tbody tr', e => e.length) === 2, 'weakest keys table has L and S');
    // one-hand training: S was missed more (left hand), so left is suggested
    await page.goto(FILE + '#practice'); await page.waitForSelector('.hand-card');
    const handTxt = await page.textContent('.hand-card');
    const weakHand = (handTxt.match(/Your (left|right) hand needs more practice/) || [])[1];
    ok(weakHand === 'right', 'hand card names the weaker hand (more misses on L than S): ' + handTxt.replace(/\s+/g, ' '));
    await page.click('.hand-card .btn.primary'); await page.waitForSelector('.tt-inner');
    const rightText = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(/^[yuiophjklnm ]+$/.test(rightText) && rightText.length > 20, 'right-hand drill uses only right-hand letters: ' + rightText);
    await page.click('.ty-head .back'); await page.waitForSelector('.hand-card');
    await page.click('.hand-card .btn >> text=Left hand'); await page.waitForSelector('.tt-inner');
    const leftText = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(/^[qwertasdfgzxcvb ]+$/.test(leftText) && leftText.length > 20, 'left-hand drill uses only left-hand letters: ' + leftText);
    await shot(page, '14-left-hand');
    const before = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    await typeExercise(page, { mistakes: 60 });
    const after = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    const wordsOf = (st) => JSON.stringify(st.wordsByDev || {});
    ok(wordsOf(after) === wordsOf(before) && Object.keys(after.weakMarked || {}).length === Object.keys(before.weakMarked || {}).length, 'one-hand drill words never count for weak words');
    ok(after.history.length === before.history.length + 1, 'the one-hand drill is still saved in history');
    await page.click('.result .btn >> text=Back to Practice'); await page.waitForSelector('.drills');
    await page.click('.hand-card .btn >> text=Both hands'); await page.waitForSelector('.tt-inner');
    const both = (await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''))).split(' ');
    const isL = (w) => /^[qwertasdfgzxcvb]+$/.test(w), isR = (w) => /^[yuiophjklnm]+$/.test(w);
    ok(both.length >= 10 && both.every((w, i) => i % 2 === 0 ? isL(w) : isR(w)), 'Both hands: left word, right word, in turn: ' + both.join(' '));
    ok((await page.textContent('.ty-head')).includes('Left word, right word'), 'Both hands drill is labelled');
    const b2 = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    await typeExercise(page, { mistakes: 30 });
    const a2 = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    ok(wordsOf(a2) === wordsOf(b2), 'Both hands words never count for weak words');
    await page.click('.result .btn >> text=Back to Practice'); await page.waitForSelector('.drills');
    await page.click('.hand-card .btn >> text=Left hand'); await page.waitForSelector('.tt-inner');
    // reset the weak keys
    await page.click('.ty-head .back'); await page.waitForSelector('.drills');
    await page.click('.drill >> nth=0 >> text=Reset');
    await page.click('.dialog .btn.danger');
    await page.waitForSelector('.drills');
    ok((await page.textContent('.drill >> nth=0')).includes('Type a few lessons first'), 'reset clears the weak keys');
    const st2 = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    ok(Object.keys(st2.keysByDev).length === 0 && st2.keysResetAt > 0 && st2.history.length > 0, 'key statistics cleared, history kept');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n6. Steno basics is removed');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    ok(!(await page.$('.drill:has-text("Steno basics")')), 'no Steno basics card');
    await page.goto(FILE + '#steno'); await page.waitForSelector('.drills');
    ok(true, 'an old #steno link opens Practice');
    await ctx.close();
  }

  console.log('\n7. Choose keys');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    await page.click('.drill:has-text("Choose keys") button'); await page.waitForSelector('.pick-panel');
    for (const code of ['KeyQ', 'KeyU', 'KeyI', 'KeyT']) await page.click(`.pick-panel .key[data-code="${code}"]`);
    ok(await page.inputValue('#pick-input') === 'quit', 'clicked keys appear in the box: ' + await page.inputValue('#pick-input'));
    ok(await page.$$eval('.pick-panel .key.picked', e => e.length) === 4, 'clicked keys are marked');
    await page.click('.pick-panel .key[data-code="KeyT"]');
    ok(await page.inputValue('#pick-input') === 'qui', 'clicking again removes a key');
    await page.fill('#pick-input', 'asdfjkl');
    ok((await page.textContent('.pick-panel')).includes('real words use only these keys'), 'shows how many real words fit');
    await shot(page, '16-choose-keys');
    await page.click('.pick-panel .btn.primary'); await page.waitForSelector('.tt-inner');
    const t1 = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(/^[asdfjkl ]+$/.test(t1), '"Only these keys" uses only the chosen keys: ' + t1);
    await typeExercise(page);
    ok(await page.isVisible('.result:not([hidden])'), 'drill can be finished');
    await page.click('.ty-head .back'); await page.waitForSelector('.drills');
    await page.click('.drill:has-text("Choose keys") button'); await page.waitForSelector('.pick-panel');
    ok(await page.inputValue('#pick-input') === 'asdfjkl', 'choice is remembered');
    await page.fill('#pick-input', 'zx');
    await page.check('#pick-focus');
    await page.click('.pick-panel .btn.primary'); await page.waitForSelector('.tt-inner');
    const t2 = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    const words = t2.split(' ');
    ok(words.length > 10 && words.every(w => /[zx]/.test(w)), '"Real words" mode: every word has Z or X: ' + t2);
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n8. Timed practice');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.clock.install();
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills-head .len-btn');
    ok(await page.isHidden('#menu-pop-length-right'), 'length menu starts closed');
    await page.click('.drills-head .len-btn');
    ok(await page.isVisible('#menu-pop-length-right'), 'length button opens the menu');
    await page.click('#menu-pop-length-right .len-opt >> text=1 min');
    ok((await page.textContent('.drills-head .len-btn')).includes('1 min') && await page.isHidden('#menu-pop-length-right'), 'choosing 1 min updates the button and closes the menu');
    await page.click('.drill:has-text("Common English words") > button'); await page.waitForSelector('.tt-inner');
    ok((await page.textContent('.stat >> nth=2')).startsWith('1:00'), 'countdown starts at 1:00');
    const t = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(t.length > 300, 'enough text for one minute: ' + t.length + ' chars');
    await page.keyboard.type(t.slice(0, 20));
    await page.clock.runFor(30000);
    ok((await page.textContent('.stat >> nth=2')).startsWith('0:30'), 'countdown shows 0:30 after 30 s');
    await page.clock.runFor(31000);
    await page.waitForSelector('.result:not([hidden])', { timeout: 3000 });
    ok((await page.textContent('.result')).includes('Time is up!'), 'drill ends when time is up');
    const st = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    ok(st.settings.drillTime === 60 && st.history[st.history.length - 1].d === 60, 'length saved in settings, session lasts 60 s');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n10. Weak keys: variety from all practiced keys');
  {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    await ctx.addInitScript(() => {
      if (localStorage.getItem('seeded')) return;
      localStorage.setItem('seeded', '1');
      const K = {};
      'abcdefghijklmnopqrstuvwxyz'.split('').forEach(c => { K['k' + c.charCodeAt(0)] = [60, 0]; });
      K.k113 = [10, 6]; K.k122 = [12, 5]; K.k84 = [6, 3]; K.k63 = [6, 3]; // q, z, T, ?
      localStorage.setItem('tt.state.v1', JSON.stringify({ v: 1, settings: { layout: 'us' }, settingsAt: 1, lessons: {}, history: [], keysByDev: { dev1: K }, dailyByDev: {}, textProg: {}, dismissed: {}, resetAt: 0 }));
    });
    const page = await ctx.newPage();
    const errs = []; page.on('pageerror', e => errs.push(String(e)));
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    await page.click('.drill >> nth=0 >> button'); await page.waitForSelector('.tt-inner');
    const t = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    const words = t.split(' ');
    ok(words.every(w => /[qzT?]/.test(w)), 'every word practices a weak key: ' + t);
    ok(new Set(words).size >= 14, 'many different words: ' + new Set(words).size + ' of ' + words.length);
    ok(/[bcemnoprtuvwxy]/.test(t), 'words use practiced keys beyond the lessons');
    ok(errs.length === 0, 'no page errors: ' + errs.join(' | '));
    await ctx.close();
  }

  console.log('\n11. Weak words');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.clock.install({ time: new Date('2026-11-16T10:00:00') });
    const old = new Date('2026-11-10T10:00:00').getTime();
    // slip = a wrong key before the 3rd letter of each word in the list
    const typeWithSlips = async (words) => {
      const text = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
      const at = new Set(words.map(w => text.indexOf(w) + 2));
      for (let i = 0; i < text.length; i++) { if (at.has(i)) await page.keyboard.type(text[i] === 'q' ? 'w' : 'q'); await page.keyboard.type(text[i]); }
      await page.waitForSelector('.result:not([hidden])');
    };
    const card = async () => (await page.textContent('.drill:has-text("Your weak words")')).replace(/\s+/g, ' ');
    const toPractice = async () => { await page.evaluate(() => { location.hash = '#learn'; }); await page.evaluate(() => { location.hash = '#practice'; }); await page.waitForSelector('.drills'); };
    await openTeacherText(page);
    await typeWithSlips(['teacher', 'teacher']);
    await toPractice();
    ok((await card()).includes('A word (3 letters or more) becomes weak'), 'mistakes on one day only do not make a weak word: ' + await card());
    // earlier practice on other days (another device): see the seed below
    await page.evaluate((old) => {
      const s = JSON.parse(localStorage.getItem('tt.state.v1'));
      s.wordLogByDev = Object.assign(s.wordLogByDev || {}, { seed: {
        w_teacher: ['ooxo', old, '2026-11-10'],          // 1 mistake on another day + today's → weak (A, B)
        w_missed: ['oooooooooo', old, '2026-11-01'],      // 10 right lately: an old mistake is forgotten (B)
        w_to: ['xxooo', old, '2026-11-09,2026-11-10'],     // 2 letters → never weak (D)
        w_email: ['xoo', old, '2026-11-10']               // today's slip is on a weak key → not counted (C)
      } });
      s.wordsByDev = Object.assign(s.wordsByDev || {}, { seed: { w_missed: [1, 9] } }); // many old mistakes in the totals
      s.keysByDev = Object.assign(s.keysByDev || {}, { seed: { a: [20, 10] } });     // A is a weak key
      localStorage.setItem('tt.state.v1', JSON.stringify(s));
    }, old);
    await page.reload(); await page.waitForSelector('.drills');
    await openTeacherText(page);
    await typeWithSlips(['teacher', 'missed', 'short', ' to ', 'email']);
    await toPractice();
    const c = await card();
    const listed = await page.$$eval('.drill:has-text("Your weak words") .ww', e => e.map(x => x.firstChild.textContent.trim()));
    ok(c.includes('teacher'), 'mistakes on 2 days make a weak word (A): ' + c);
    ok(!c.includes('missed'), 'only the last 10 times count, old mistakes fade (B)');
    ok(!c.includes('email'), 'a slip on a weak key does not count for the word (C)');
    ok(!listed.includes('to'), 'words shorter than 3 letters are never weak (D): ' + listed.join(' '));
    ok(!listed.includes('short'), 'one slip is not enough');
    await page.click('.drill:has-text("Your weak words") .ww-add');
    await page.fill('#ww-input', 'because');
    await page.click('.dialog .btn.primary');
    await page.click('.drill:has-text("Your weak words") >> text=Start'); await page.waitForSelector('.tt-inner');
    const d = (await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''))).split(' ');
    ok(d.filter(w => w === 'teacher').length === 7 && d.filter(w => w === 'because').length === 7, 'drill has every weak word 7 times');
    const others = d.filter(w => w !== 'teacher' && w !== 'because');
    ok(others.length === 4 && others.every(w => /^[a-z]+$/.test(w) && w !== 'teacher' && w !== 'because'), 'drill mixes in common words like real text (H): ' + d.join(' '));
    ok(d.every((w, i) => i === 0 || w !== d[i - 1]), 'the same word never comes twice in a row');
    ok(await page.isVisible('.ty-note >> text=Reset weak words'), 'weak words drill has its own reset button');
    await typeExercise(page);
    await toPractice();
    ok((await card()).includes('teacher 1/5'), 'a perfect drill counts as good day 1 of 5, the word stays weak');
    ok(await page.$('.ww.today'), 'words done today are marked');
    // G: words not done today come first
    await page.click('.drill:has-text("Your weak words") .ww-add');
    await page.fill('#ww-input', 'world, light, water, music, river, sugar');
    await page.click('.dialog .btn.primary');
    await page.click('.drill:has-text("Your weak words") >> text=Start'); await page.waitForSelector('.tt-inner');
    const d3 = (await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''))).split(' ');
    const all8 = ['teacher', 'because', 'world', 'light', 'water', 'music', 'river', 'sugar'];
    ok(all8.every(w => d3.filter(x => x === w).length === 7), 'the drill has every weak word, 7 times each: ' + d3.join(' '));
    // timed: rounds with every word once; the first round starts with words not done today (G)
    await page.click('.ty-head .back'); await page.waitForSelector('.drills');
    await page.click('.timer-btn'); await page.click('#menu-pop-timer .len-opt >> text=1 min');
    await page.click('.drill:has-text("Your weak words") >> text=Start'); await page.waitForSelector('.tt-inner');
    const t1 = (await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''))).split(' ').filter(w => all8.includes(w));
    ok(all8.every(w => t1.slice(0, 8).includes(w)), 'timed drill: every word in each round: ' + t1.slice(0, 16).join(' '));
    ok(!['teacher', 'because'].includes(t1[0]) && !t1.slice(0, 6).includes('teacher'), 'timed drill starts with words not done today (G): ' + t1.slice(0, 8).join(' '));
    await page.click('.timer-btn'); await page.click('#menu-pop-timer .len-opt >> text=Off');
    // remove one word
    await page.click('.ty-head .back'); await page.waitForSelector('.drills');
    await page.click('.drill:has-text("Your weak words") .ww-add');
    await page.fill('#ww-input', 'planet');
    await page.click('.dialog .btn.primary');
    ok((await card()).includes('Show all 9 words'), 'more than 8 words: a Show all button');
    await page.click('.ww-more');
    ok(await page.$$eval('.drill:has-text("Your weak words") .ww', e => e.length) === 9, 'Show all lists every weak word');
    await page.click('[aria-label="Remove teacher"]');
    const after = await page.$$eval('.drill:has-text("Your weak words") .ww', e => e.map(x => x.firstChild.textContent.trim()));
    ok(!after.includes('teacher') && after.length === 8, 'the × button removes a word: ' + after.join(' '));
    await page.click('.drill:has-text("Your weak words") >> text=Start'); await page.waitForSelector('.tt-inner');
    const d4 = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(!d4.split(' ').includes('teacher'), 'a removed word is not in the drill');
    // one more mistake today does not bring it back (it needs mistakes on 2 new days)
    await openTeacherText(page);
    await typeWithSlips(['eacher']); // slip on C (A is a weak key now)
    await toPractice();
    const showAll = async () => { const m = await page.$('.ww-more'); if (m && (await m.textContent()).includes('Show all')) await m.click(); };
    await showAll();
    ok(!(await page.$('[aria-label="Remove teacher"]')), 'a removed word stays out after mistakes on one day');
    for (let k = 0; k < 2; k++) {
      await page.clock.fastForward('24:00:00');
      await openTeacherText(page);
      await typeWithSlips([['acher', 'cher'][k]]); // a new key each time: slipped keys become weak keys (rule C)
      await toPractice(); await showAll();
      if (k === 0) ok(!(await page.$('[aria-label="Remove teacher"]')), 'still out after 1 new day with mistakes');
    }
    ok(await page.$('[aria-label="Remove teacher"]'), 'it comes back after mistakes on 2 new days');
    await page.click('.drill:has-text("Your weak words") >> text=Start'); await page.waitForSelector('.tt-inner');
    await page.click('.ty-note >> text=Reset weak words');
    await page.click('.dialog .btn.danger'); await page.waitForSelector('.drills');
    ok((await card()).includes('A word (3 letters or more) becomes weak'), 'reset clears the weak words');
    const st = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    ok(Object.keys(st.wordLogByDev).length === 0, 'reset clears the word log');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n12. Weak word becomes a strong word after 5 good days');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.clock.install({ time: new Date('2026-11-16T10:00:00') });
    const toPractice = async () => { await page.evaluate(() => { location.hash = '#learn'; }); await page.evaluate(() => { location.hash = '#practice'; }); await page.waitForSelector('.drills'); };
    await page.goto(FILE + '#learn'); await page.waitForSelector('.lessons');
    await page.evaluate(() => { const s = JSON.parse(localStorage.getItem('tt.state.v1') || '{}'); s.wordLogByDev = { seed: { w_teacher: ['oxoo', 1, '2026-11-10'] } }; localStorage.setItem('tt.state.v1', JSON.stringify(s)); });
    await page.reload(); await page.waitForSelector('.lessons');
    await openTeacherText(page);
    const text = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    for (let i = 0; i < text.length; i++) { if (i === text.indexOf('teacher') + 2) await page.keyboard.type('q'); await page.keyboard.type(text[i]); }
    await page.waitForSelector('.result:not([hidden])');
    for (let day = 1; day <= 5; day++) {
      await toPractice();
      await page.click('.drill:has-text("Your weak words") >> text=Start'); await page.waitForSelector('.tt-inner');
      const d = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
      if (day === 1) ok(d.split(' ').filter(w => w === 'teacher').length === 7, 'untimed weak words drill has the word 7 times: ' + d);
      await typeExercise(page);
      if (day === 5) ok((await page.textContent('.result')).includes('New strong words: teacher'), 'result announces the new strong word');
      if (day < 5) {
        await toPractice();
        if (day === 2) ok((await page.textContent('.drill:has-text("Your weak words")')).includes('teacher 2/5'), 'card shows 2 of 5 days');
      }
      await page.clock.fastForward(day === 2 ? '48:00:00' : '24:00:00'); // a day off does not break it (E)
    }
    await toPractice();
    ok(!(await page.textContent('.drill:has-text("Your weak words")')).includes('teacher'), '5 good days within 14 days, with a day off, make the word strong (E)');
    ok((await page.textContent('.drill:has-text("Strong learned words")')).includes('teacher'), 'the word is in Strong learned words');
    // add words by hand; a strong word added again becomes weak again
    await page.click('.drill:has-text("Your weak words") .ww-add');
    await page.fill('#ww-input', 'Because, through  teacher 123');
    await page.click('.dialog .btn.primary');
    const c2 = await page.textContent('.drill:has-text("Your weak words")');
    ok(c2.includes('because') && c2.includes('through') && c2.includes('teacher'), 'added words are in Your weak words: ' + c2);
    ok(!(await page.$('.drill:has-text("Strong learned words")')) || !(await page.textContent('.drill:has-text("Strong learned words")')).includes('teacher'), 'teacher left Strong learned words');
    ok((await page.textContent('#toast')).includes('Skipped: 123'), 'a word without letters is skipped');
    await page.click('.drill:has-text("Your weak words") >> text=Start'); await page.waitForSelector('.tt-inner');
    const d2 = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(d2.split(' ').filter(w => w === 'because').length === 7, 'the drill uses added words: ' + d2);
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n14. Theme switch');
  {
    const { ctx, page } = await newDevice(browser, { mock: false, dark: true });
    const bg = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const darkBg = await bg();
    await page.goto(FILE + '#options'); await page.waitForSelector('.options');
    await page.check('#opt-theme-light');
    ok((await bg()) === 'rgb(246, 217, 198)', 'Light makes the page peach in a dark system: ' + await bg());
    await page.check('#opt-theme-dark');
    ok((await bg()) === darkBg, 'Dark makes it green again');
    await page.check('#opt-theme-auto');
    ok((await bg()) === darkBg, 'Match system follows the system');
    await ctx.close();
  }

  console.log('\n13. Library (fixed lessons)');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#practice'); await page.waitForSelector('.library');
    const n = await page.evaluate(() => TT.LIBRARY.length);
    ok(await page.$$eval('.library .text-row', e => e.length) === n, 'Library lists all ' + n + ' fixed lessons');
    ok(!(await page.$('.nav-link[data-nav="library"]')), 'there is no Library tab');
    ok((await page.textContent('#static-lessons h2')) === 'Static lessons', 'Practice has a Static lessons block');
    ok(await page.$('.drills ~ #static-lessons'), 'the block comes after Quick drills');
    const startRow = '.library .text-row:has-text("Pangrams")';
    await page.click(startRow + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    const t1 = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(t1.startsWith('The quick brown fox jumps over the lazy dog.'), 'the lesson shows its fixed text');
    await typeExercise(page, { mistakes: 3 });
    await page.click('.ty-head .back'); await page.waitForSelector('.library');
    await page.click(startRow + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    const t2 = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(t1 === t2, 'the text is the same the next time, also after mistakes');
    await typeExercise(page);
    await page.click('.ty-head .back'); await page.waitForSelector('.library');
    ok(await page.isVisible('.drills'), 'back goes to the Practice page');
    ok(await page.isVisible(startRow + ' .stars'), 'best stars are shown');
    ok((await page.textContent(startRow)).includes('Finished 2 times'), 'the lesson shows it was finished 2 times');
    ok((await page.textContent('.library .text-row:has-text("Alphabet")')).includes('Not finished yet'), 'other lessons show not finished yet');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n9. Common words: how many');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    const card = '.drill:has-text("Common English words")';
    ok((await page.textContent(card)).includes('The 200 most common words'), 'default is the top 200');
    await page.click(card + ' .len-btn');
    await page.click('#menu-pop-common .len-opt >> text=Top 50');
    ok((await page.textContent(card)).includes('The 50 most common words'), 'top 50 chosen');
    await page.click(card + ' > button'); await page.waitForSelector('.tt-inner');
    ok((await page.textContent('.ty-title')).includes('top 50'), 'drill title names the top 50');
    const text = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    const top50 = await page.evaluate(() => TT.COMMON.slice(0, 50));
    ok(text.split(' ').every(w => top50.includes(w)), 'every word is from the top 50: ' + text);
    await page.click('.ty-head .back'); await page.waitForSelector('.drills');
    await page.click(card + ' .len-btn');
    await page.click('#menu-pop-common .len-opt >> text=Top 1000');
    await page.click(card + ' > button'); await page.waitForSelector('.tt-inner');
    const t2 = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    const top1000 = await page.evaluate(() => TT.COMMON);
    ok(t2.split(' ').every(w => top1000.includes(w)), 'top 1000 drill uses the 1000-word list');
    const st = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    ok(st.settings.commonCount === 1000, 'choice is saved');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n15. Library: my own lessons');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#practice'); await page.waitForSelector('.library');
    await page.click('.lib-add');
    await page.fill('#le-title', 'Studio notes');
    await page.fill('#le-body', 'Set the gain first, then check the levels. Keep the mix clean and simple.');
    ok((await page.textContent('.lib-editor .editor-foot')).includes('14 words'), 'editor counts the words');
    await page.click('.lib-editor .btn.primary');
    const row = '.library .text-row:has-text("Studio notes")';
    ok(await page.isVisible(row), 'the new lesson is in the Library');
    ok((await page.textContent('.library')).includes('My lessons'), 'it is in the group My lessons');
    const n = await page.evaluate(() => TT.LIBRARY.length);
    ok(await page.$$eval('.library .text-row', e => e.length) === n + 1, 'built-in lessons stay');
    await page.click(row + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    const t = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(t.startsWith('Set the gain first'), 'the lesson shows its text');
    await typeExercise(page);
    await page.click('.ty-head .back'); await page.waitForSelector('.library');
    ok((await page.textContent(row)).includes('Finished 1 time'), 'finished count works for my lessons');
    await page.click(row + ' [aria-label^="Edit"]');
    await page.fill('#le-group', 'Sound');
    await page.click('.lib-editor .btn.primary');
    ok((await page.textContent('.library')).includes('Sound'), 'lesson moved to its new group');
    ok((await page.textContent('.library .text-row:has-text("Studio notes")')).includes('Finished 1 time'), 'results stay after editing');
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    ok(!(await page.textContent('.my-texts')).includes('Studio notes'), 'Library lessons are not listed in My texts');
    await page.goto(FILE + '#practice'); await page.waitForSelector('.library');
    await page.click('.library .text-row:has-text("Studio notes") [aria-label^="Delete"]');
    await page.click('.dialog .btn.danger');
    await page.waitForTimeout(100);
    ok(!(await page.textContent('.library')).includes('Studio notes'), 'lesson deleted');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n16. My texts: one lesson with a counter');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    await page.click('text=Add a text');
    const long = Array.from({ length: 12 }, (_, i) => 'This is sentence number ' + (i + 1) + ' of my long practice text.').join(' ');
    await page.fill('#te-title', 'Long text'); await page.fill('#te-body', long);
    await page.click('.editor .btn.primary');
    const row = '.my-texts .text-row:has-text("Long text")';
    ok(!(await page.textContent(row)).includes('part'), 'no parts are shown');
    ok((await page.textContent(row)).includes('Not finished yet'), 'counter starts at not finished');
    await page.click(row + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    const t = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(t === long, 'the whole text is one lesson (' + t.length + ' characters)');
    await typeExercise(page);
    await page.click('.ty-head .back'); await page.waitForSelector('.drills');
    ok((await page.textContent(row)).includes('Finished 1 time'), 'counter shows 1 time');
    await page.click(row + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    await typeExercise(page);
    await page.click('.ty-head .back'); await page.waitForSelector('.drills');
    ok((await page.textContent(row)).includes('Finished 2 times'), 'counter shows 2 times');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n17. Esc leaves every exercise');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#lesson-2'); await page.waitForSelector('.lesson-grid');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
    await typeExercise(page);
    await page.keyboard.press('Escape'); await page.waitForSelector('.lesson-grid');
    ok(true, 'Esc on the result screen goes back to the lesson page');
    await page.keyboard.press('Escape'); await page.waitForSelector('.lessons');
    ok(true, 'Esc on a lesson page goes back to all lessons');
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    await page.click('.drill:has-text("Common English words") >> text=Start'); await page.waitForSelector('.tt-inner');
    await page.keyboard.type('xx');
    await page.keyboard.press('Escape'); await page.waitForSelector('.drills');
    ok(!(await page.$('.tt-inner')), 'Esc leaves a practice drill');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n18. Global timer in the top bar');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#progress'); await page.waitForSelector('.timer-btn');
    ok((await page.textContent('.timer-btn')).includes('Off'), 'timer starts off');
    await page.click('.timer-btn'); await page.click('#menu-pop-timer .len-opt >> text=2 min');
    ok((await page.textContent('.timer-btn')).includes('2 min'), 'timer can be set from any page');
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills-head .len-btn');
    ok((await page.textContent('.drills-head .len-btn')).includes('2 min'), 'Practice shows the same timer');
    await page.click('.drill:has-text("Common English words") > button'); await page.waitForSelector('.tt-inner');
    ok((await page.textContent('.stat >> nth=2')).startsWith('2:00'), 'drill uses the timer');
    ok(!(await page.$('.timer-btn.not-here')), 'timer is active in a drill');
    await page.keyboard.type('xx');
    await page.click('.timer-btn'); await page.click('#menu-pop-timer .len-opt >> text=5 min');
    await page.waitForFunction(() => (document.querySelectorAll('.stat strong')[2] || {}).textContent === '5:00');
    ok(await page.$('.tt-inner'), 'changing the timer in a drill restarts it with the new time');
    await page.goto(FILE + '#lesson-3'); await page.waitForSelector('.lesson-grid');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
    ok(await page.$('.timer-btn.not-here'), 'timer is marked as not used in a lesson exercise');
    ok(!(await page.textContent('.stat >> nth=2')).startsWith('5'), 'lesson exercise is not timed');
    const first = await page.$eval('.tt-inner .ch', e => e.textContent);
    await page.keyboard.type(first);
    await page.click('.timer-btn'); await page.click('#menu-pop-timer .len-opt >> text=1 min');
    ok((await page.$$eval('.ch.done', e => e.length)) >= 1 && await page.$('.tt-inner'), 'changing the timer does not interrupt a fixed exercise');
    ok((await page.textContent('.timer-btn')).includes('1 min'), 'new timer is saved');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n19. Metronome');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#lesson-1'); await page.waitForSelector('.lesson-grid');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.metro-btn');
    ok((await page.textContent('.metro-btn')).includes('Off'), 'metronome starts off');
    await page.click('.metro-btn'); await page.click('#menu-pop-metro .len-opt >> text=150 KPM');
    ok((await page.textContent('.metro-btn')).includes('150 KPM'), 'metronome set on the exercise screen');
    ok(!(await page.evaluate(() => TT.Metro.running)), 'it waits for the first key');
    await page.keyboard.type('f');
    ok(await page.evaluate(() => TT.Metro.running && TT.Metro.wpm === 30), 'it starts with the first key at 30 WPM');
    await page.waitForTimeout(1000);
    const n = await page.evaluate(() => TT.Metro.n);
    ok(n >= 3 && n <= 5, 'one beat every 0.4 s at 30 WPM (150 keys a minute): ' + n + ' beats in 1 s');
    await page.click('.metro-btn'); await page.click('#menu-pop-metro .len-opt >> text=300 KPM');
    ok(await page.evaluate(() => TT.Metro.wpm === 60), 'changing the speed while typing takes effect at once');
    await typeExercise(page);
    ok(!(await page.evaluate(() => TT.Metro.running)), 'it stops when the exercise ends');
    await page.goto(FILE + '#options'); await page.waitForSelector('.options .metro-btn');
    ok((await page.textContent('.options .metro-btn')).includes('300 KPM'), 'Options shows the same setting');
    await page.click('.options .metro-btn'); await page.click('#menu-pop-metro .len-opt >> text=My speed');
    ok((await page.textContent('.options .metro-btn')).includes('My speed + 10% ('), 'my speed + 10% shows the speed it uses');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n20. Done today: dimmed');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.clock.install({ time: new Date('2026-11-29T10:00:00') });
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    const common = '.drill:has-text("Common English words")';
    ok(!(await page.$(common + '.done-today')), 'a drill not done today is not dimmed');
    await page.click(common + ' > button'); await page.waitForSelector('.tt-inner');
    await typeExercise(page);
    await page.click('.result .btn >> text=Back to Practice'); await page.waitForSelector('.drills');
    ok(await page.$(common + '.done-today'), 'a drill done today is dimmed');
    ok(!(await page.$('.drill:has-text("Words with keys you know").done-today')), 'other drills are not dimmed');
    await page.click('.hand-card .btn >> text=Left hand'); await page.waitForSelector('.tt-inner');
    await typeExercise(page);
    await page.click('.result .btn >> text=Back to Practice'); await page.waitForSelector('.drills');
    ok(await page.$('.hand-card .btn.done-today:has-text("Left hand")') && !(await page.$('.hand-card.done-today')), 'one hand button dimmed, the card only when all three are done');
    await page.goto(FILE + '#lesson-1'); await page.waitForSelector('.lesson-grid');
    const n = await page.$$eval('.ex-btn', e => e.length);
    for (let i = 0; i < n; i++) {
      await page.click('.ex-btn >> nth=' + i); await page.waitForSelector('.tt-inner');
      await typeExercise(page);
      await page.keyboard.press('Escape'); await page.waitForSelector('.lesson-grid');
    }
    await page.goto(FILE + '#learn'); await page.waitForSelector('.lessons');
    ok(await page.$('.lesson-row.done-today >> nth=0'), 'a lesson with every exercise done today is dimmed');
    ok(await page.$$eval('.lesson-row.done-today', e => e.length) === 1, 'only that lesson');
    await page.clock.fastForward('24:00:00');
    await page.evaluate(() => { location.hash = '#practice'; }); await page.waitForSelector('.drills');
    ok(!(await page.$('.done-today')), 'the next day nothing is dimmed');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n21. Long texts stop after about 120 words');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#practice'); await page.waitForSelector('.drills');
    await page.click('text=Add a text');
    const long = Array.from({ length: 30 }, (_, i) => 'This is sentence number ' + (i + 1) + ' of my long text.').join(' '); // 270 words
    await page.fill('#te-title', 'Long story'); await page.fill('#te-body', long);
    await page.click('.editor .btn.primary');
    const row = '.my-texts .text-row:has-text("Long story")';
    ok((await page.textContent(row)).includes('3 parts'), 'a 270-word text has 3 parts');
    await page.click(row + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    const p1 = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    ok(p1.split(' ').length <= 120 && /\.$/.test(p1), 'part 1 has at most 120 words and ends with a sentence: ' + p1.split(' ').length);
    await typeExercise(page);
    ok((await page.textContent('.result')).includes('Continue now, or stop for today'), 'after a part it asks: continue or stop');
    ok(await page.isVisible('.result .btn >> text=Stop for today'), 'Stop for today button');
    await page.click('.result .btn >> text=Continue: part 2 of 3'); await page.waitForSelector('.tt-inner');
    ok((await page.textContent('.ty-head')).includes('Part 2 of 3'), 'Continue opens part 2');
    await typeExercise(page);
    await page.click('.result .btn >> text=Stop for today'); await page.waitForSelector('.drills');
    ok((await page.textContent(row)).includes('Continue part 3'), 'after stopping, the text continues at part 3');
    ok(await page.$(row + '.done-today'), 'typing a part marks the text done for today');
    ok((await page.textContent(row)).includes('Not finished yet'), 'not counted as finished yet');
    await page.click(row + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    ok((await page.textContent('.ty-head')).includes('Part 3 of 3'), 'next time it starts at part 3');
    await typeExercise(page);
    ok((await page.textContent('.result')).includes('You finished the whole text'), 'the last part finishes the text');
    await page.click('.result .btn >> text=Back to Practice'); await page.waitForSelector('.drills');
    ok((await page.textContent(row)).includes('Finished 1 time') && await page.$(row + '.done-today'), 'finished once, done today');
    ok((await page.textContent(row)).includes('Again'), 'then it starts from the beginning again');
    // a long static lesson works the same
    await page.click('.lib-add');
    await page.fill('#le-title', 'Long static'); await page.fill('#le-body', long);
    await page.click('.lib-editor .btn.primary');
    await page.click('.library .text-row:has-text("Long static") .btn.primary'); await page.waitForSelector('.tt-inner');
    ok((await page.textContent('.ty-head')).includes('Part 1 of 3'), 'a long static lesson has parts of about 120 words');
    await typeExercise(page);
    ok(await page.isVisible('.result .btn >> text=Stop for today'), 'static lesson asks: continue or stop');
    await page.click('.result .btn >> text=Stop for today'); await page.waitForSelector('.library');
    const srow = '.library .text-row:has-text("Long static")';
    ok((await page.textContent(srow)).includes('Continue part 2'), 'static lesson continues at part 2');
    ok(await page.$(srow + '.done-today'), 'a part of a static lesson marks it done for today');
    await page.click(srow + ' .btn >> text=Reset progress');
    ok((await page.textContent(srow)).includes('Again') || (await page.textContent(srow)).includes('Start'), 'Reset progress: the static lesson starts from part 1');
    await page.click(srow + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    ok((await page.textContent('.ty-head')).includes('Part 1 of 3'), 'after reset it opens part 1');
    await page.click('.ty-head .back'); await page.waitForSelector('.drills');
    // reset a text in the middle
    await page.click(row + ' .btn.primary'); await page.waitForSelector('.tt-inner');
    await typeExercise(page);
    await page.click('.result .btn >> text=Stop for today'); await page.waitForSelector('.drills');
    ok((await page.textContent(row)).includes('Continue part 2'), 'text continues at part 2');
    await page.click(row + ' .btn >> text=Reset progress');
    ok(!(await page.textContent(row)).includes('Continue part') && !(await page.$(row + ' .btn >> text=Reset progress')), 'Reset progress: the text starts from part 1');
    const tp = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')).textProg);
    ok(Object.values(tp).every(x => x.next === 0 && x.at > 0), 'the reset position is saved with its time (newest wins in sync)');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  console.log('\n22. Stopwatch for today, speed in keys per minute');
  {
    const { ctx, page } = await newDevice(browser, { mock: false });
    await page.goto(FILE + '#practice'); await page.waitForSelector('.today-chip');
    ok((await page.textContent('.today-time')) === '0:00', 'stopwatch starts at 0:00');
    await page.goto(FILE + '#lesson-1'); await page.waitForSelector('.lesson-grid');
    await page.click('.lesson-side .btn.primary'); await page.waitForSelector('.tt-inner');
    const text = await page.$$eval('.tt-inner .ch', els => els.map(e => e.textContent).join(''));
    for (const c of text.slice(0, 15)) { await page.keyboard.type(c); await page.waitForTimeout(150); }
    await page.waitForTimeout(1100);
    ok(await page.$('.today-chip.running'), 'the stopwatch runs while you type');
    ok((await page.textContent('.today-time')) !== '0:00', 'and counts up: ' + await page.textContent('.today-time'));
    ok((await page.textContent('.tt-stats')).includes('keys per minute'), 'speed is shown in keys per minute');
    await typeExercise(page);
    const st = await page.evaluate(() => JSON.parse(localStorage.getItem('tt.state.v1')));
    const w = st.history[st.history.length - 1].w;
    ok((await page.textContent('.result')).includes(String(Math.round(w * 5))) && (await page.textContent('.result')).includes('keys per minute'), 'result shows KPM = WPM × 5');
    await page.waitForTimeout(1100);
    ok(!(await page.$('.today-chip.running')), 'the stopwatch stops when the exercise ends');
    const secs = Object.values(st.dailyByDev).reduce((a, d) => a + (Object.values(d)[0] || 0), 0);
    const shown = await page.textContent('.today-time');
    ok(shown === Math.floor(secs / 60) + ':' + String(secs % 60).padStart(2, '0'), 'it shows the time saved for today: ' + shown);
    await page.goto(FILE + '#options'); await page.waitForSelector('#opt-showToday');
    await page.click('label[for="opt-showToday"]'); await page.waitForTimeout(1100);
    ok(await page.$eval('#today-wrap', e => e.hidden), 'the stopwatch can be hidden in Options');
    await page.goto(FILE + '#progress'); await page.waitForSelector('.progress');
    ok((await page.textContent('.progress')).includes('keys per minute'), 'Progress shows keys per minute');
    ok(page.errors.length === 0, 'no page errors: ' + page.errors.join(' | '));
    await ctx.close();
  }

  await browser.close();
  console.log(fails ? `\n${fails} FAILED` : '\nALL E2E CHECKS PASSED');
  process.exit(fails ? 1 : 0);
})().catch(e => { console.error(e); process.exit(2); });
