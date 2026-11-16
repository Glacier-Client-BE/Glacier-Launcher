import fs from 'node:fs';
import path from 'node:path';

const dirs = fs.readdirSync('design-extract');
for (const d of dirs) {
  const dir = path.join('design-extract', d);
  if (!fs.statSync(dir).isDirectory()) continue;
  for (const f of fs.readdirSync(dir)) {
    if (!f.startsWith('page-')) continue;
    const html = fs.readFileSync(path.join(dir, f), 'utf8');
    const title = (html.match(/<title>([\s\S]*?)<\/title>/) || [])[1] || '';
    const styleMatches = [...html.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)];
    const style = styleMatches.map(m => m[1]).join('\n\n');
    fs.writeFileSync(path.join(dir, f.replace('.html', '.css')), style);
    const body = (html.match(/<body[^>]*>([\s\S]*)<\/body>/) || [])[1] || '';
    fs.writeFileSync(path.join(dir, f.replace('.html', '.body.html')), body);
    console.log(f, '|', title, '| style:', style.length, '| body:', body.length);
  }
}
