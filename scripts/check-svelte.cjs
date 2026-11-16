// Compile one or more .svelte files without bundling, so parallel agents can
// verify syntax and template nesting quickly.
const fs = require('fs');
const path = require('path');
const { compile } = require(path.join(__dirname, '..', 'frontend', 'node_modules', 'svelte', 'src', 'compiler', 'index.js'));

const files = process.argv.slice(2);
if (files.length === 0) {
  console.error('usage: node scripts/check-svelte.cjs <file.svelte> [...]');
  process.exit(2);
}
let failed = 0;
for (const file of files) {
  const src = fs.readFileSync(file, 'utf8');
  try {
    compile(src, { filename: path.basename(file), generate: 'client' });
    console.log('OK  ', file);
  } catch (e) {
    failed++;
    const line = e.start ? `:${e.start.line}:${e.start.column}` : '';
    console.log(`FAIL ${file}${line} — ${String(e.message).split('\n')[0]}`);
  }
}
process.exit(failed ? 1 : 0);
