import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

const files = process.argv.slice(2);
const outRoot = 'design-extract';

for (const file of files) {
  const html = fs.readFileSync(file, 'utf8');
  const base = path.basename(file, '.html').replace(/\s+/g, '-');
  const outDir = path.join(outRoot, base);
  fs.mkdirSync(outDir, { recursive: true });

  const m = html.match(/<script type="__bundler\/manifest">([\s\S]*?)<\/script>/);
  const t = html.match(/<script type="__bundler\/template">([\s\S]*?)<\/script>/);
  const p = html.match(/<script type="__bundler\/page_order">([\s\S]*?)<\/script>/);
  const manifest = JSON.parse(m[1]);
  const template = JSON.parse(t[1]);
  const pageOrder = p ? JSON.parse(p[1]) : [];
  const pageSet = new Set(pageOrder);

  fs.writeFileSync(path.join(outDir, 'template.html'), template);

  const assetMap = {};
  for (const [uuid, entry] of Object.entries(manifest)) {
    let buf = Buffer.from(entry.data, 'base64');
    if (entry.compressed) buf = zlib.gunzipSync(buf);
    if (pageSet.has(uuid)) {
      fs.writeFileSync(path.join(outDir, 'page-' + uuid.slice(0, 8) + '.html'), buf);
      assetMap[uuid] = 'page-' + uuid.slice(0, 8) + '.html';
    } else {
      const ext = (entry.mime.split('/')[1] || 'bin').replace(/[^a-z0-9]/gi, '');
      const name = 'a-' + uuid.slice(0, 8) + '.' + ext;
      fs.writeFileSync(path.join(outDir, name), buf);
      assetMap[uuid] = name;
    }
  }
  fs.writeFileSync(path.join(outDir, 'manifest.json'), JSON.stringify({ pageOrder, assetMap }, null, 2));
  console.log(base, 'pages:', pageOrder.length, 'assets:', Object.keys(manifest).length);
}
