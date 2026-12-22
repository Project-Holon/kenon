// The notes of a GitHub release: the version's section of CHANGELOG.md and
// what the builds are.
//
//   node tools/release-notes.mjs 0.2.7
import { readFileSync } from "node:fs";

const version = process.argv[2];
const text = readFileSync(new URL("../CHANGELOG.md", import.meta.url), "utf8").replace(/\r\n/g, "\n");
const section = text.split(/^## /m).find((s) => s.split("\n", 1)[0].trim() === version);
if (!version || !section) {
  console.error(`CHANGELOG.md has no section "## ${version}"`);
  process.exit(1);
}
console.log(section.slice(section.indexOf("\n") + 1).trim());
console.log("\n---\n\nBuilds for Windows (installer), Linux (AppImage, deb, rpm) and macOS (universal dmg). The builds are not signed.");
