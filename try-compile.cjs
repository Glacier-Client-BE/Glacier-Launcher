const fs = require('fs');
const { compile } = require('./frontend/node_modules/svelte/src/compiler/index.js');
const src = fs.readFileSync('frontend/src/App.svelte', 'utf8');
try {
  compile(src, { filename: 'App.svelte', generate: 'client' });
  console.log('OK');
} catch (e) {
  console.log('name', e.name, 'code', e.code);
  console.log('message', e.message);
  console.log('start', e.start);
  console.log(String(e.stack).split('\n').slice(0, 22).join('\n'));
}
