// Exports the lesson content and keyboard layouts from the JavaScript app as JSON for the Rust crate.
// Run: node rust/export-content.js
const fs = require('fs'), path = require('path');
global.TT = {};
['content.js', 'library.js', 'layouts.js'].forEach(f => require(path.join(__dirname, '..', 'src', f)));
const course = TT.COURSE.map(l => ({ id: l.id, part: l.part, numRow: l.numRow || null, title: l.title, newChars: l.newChars || '', show: l.show || [], wpm: l.wpm, intro: l.intro || '', en: l.en, ex: (l.ex || []).map(e => ({ t: e.t, n: e.n || null })) }));
const out = {
  // the lessons are not exported any more: they live in core/data/course-en.json and course-ua.json
  symbolSentences: TT.SYMBOL_SENTENCES, handWords: TT.HAND_WORDS, common: TT.COMMON, words: TT.WORDS,
  library: TT.LIBRARY.map(l => ({ id: l.id, group: l.group, title: l.title, note: l.note || '', text: l.text })),
};
const layouts = { fingers: TT.FINGERS, phys: TT.PHYS, order: TT.PRESET_ORDER, presets: TT.PRESETS };
fs.writeFileSync(path.join(__dirname, 'core', 'data', 'content.json'), JSON.stringify(out, null, 1));
fs.writeFileSync(path.join(__dirname, 'core', 'data', 'layouts.json'), JSON.stringify(layouts, null, 1));
console.log('lessons', course.length, 'library', out.library.length);
