// latest.json, the file an installed kenon reads to update itself
// (docs/updates.md): each system's installer and its signature.
//
//   node tools/update-json.mjs 0.2.8 FOLDER-WITH-THE-SIG-FILES > latest.json
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const [version, folder] = process.argv.slice(2);
if (!version || !folder) {
  console.error("usage: node tools/update-json.mjs VERSION FOLDER");
  process.exit(1);
}
const sigs = readdirSync(folder).filter((f) => f.endsWith(".sig"));

// Tauri's names. An .msi install must get the .msi, not the setup program.
const WANTED = [
  [/-setup\.exe\.sig$/, ["windows-x86_64", "windows-x86_64-nsis"]],
  [/\.msi\.sig$/, ["windows-x86_64-msi"]],
  [/\.AppImage\.sig$/, ["linux-x86_64"]],
  [/\.app\.tar\.gz\.sig$/, ["darwin-x86_64", "darwin-aarch64"]],
];

const platforms = {};
for (const [pattern, names] of WANTED) {
  const found = sigs.filter((f) => pattern.test(f));
  if (found.length !== 1) {
    console.error(`${pattern}: expected one signature, found ${found.length} (${sigs.join(", ")})`);
    process.exit(1);
  }
  const file = found[0].slice(0, -".sig".length);
  const entry = {
    signature: readFileSync(join(folder, found[0]), "utf8").trim(),
    url: `https://github.com/Project-Holon/kenon/releases/download/v${version}/${file}`,
  };
  for (const name of names) platforms[name] = entry;
}
console.log(JSON.stringify({ version, pub_date: new Date().toISOString(), platforms }, null, 2));
