const fs = require('fs');
const { compile } = require('./frontend/node_modules/svelte/src/compiler/index.js');
const lines = fs.readFileSync('frontend/src/App.svelte', 'utf8').split('\n');
function test(label, cut) {
  const copy = lines.slice();
  copy.splice(cut[0] - 1, cut[1] - cut[0] + 1, '<!-- CUT -->');
  try {
    compile(copy.join('\n'), { filename: 'App.svelte', generate: 'client' });
    console.log('OK  ', label);
  } catch (e) {
    console.log('FAIL', label, '->', e.start && e.start.line, e.message.split('\n')[0]);
  }
}
test('cut horizon card 3066-3081', [3066, 3081]);
test('cut bedrock card 3099-3113', [3099, 3113]);
test('cut java card 3083-3098', [3083, 3098]);
test('cut both cards 3083-3112', [3083, 3112]);
