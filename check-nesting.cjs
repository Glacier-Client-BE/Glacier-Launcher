const fs = require('fs');
const lines = fs.readFileSync('frontend/src/App.svelte', 'utf8').split('\n');
const stack = [];
const pushTags = new Set(['div', 'section', 'aside', 'main', 'article', 'header', 'footer', 'nav', 'ul', 'li', 'detail', 'summary', 'form']);
const tagRe = /<\/?([a-zA-Z][a-zA-Z0-9]*)\b[^>]*>/g;
for (let i = 2770; i < 3170; i++) {
  const line = lines[i - 1] ?? '';
  let m;
  tagRe.lastIndex = 0;
  while ((m = tagRe.exec(line))) {
    const t = m[1].toLowerCase();
    if (!pushTags.has(t)) continue;
    if (m[0].startsWith('</')) {
      if (!stack.length) { console.log(`UNDERFLOW at ${i} closing ${t}`); continue; }
      const top = stack.pop();
      if (top.tag !== t) console.log(`MISMATCH at ${i}: closing ${t}, open was ${top.tag} (line ${top.line})`);
    } else if (!m[0].endsWith('/>')) {
      stack.push({ tag: t, line: i });
    }
  }
}
console.log('stack left:', stack.map(s => `${s.tag}@${s.line}`).join(', '));
