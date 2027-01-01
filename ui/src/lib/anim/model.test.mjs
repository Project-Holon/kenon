// node --experimental-strip-types src/lib/anim/model.test.mjs <scripts.json>
// (scripts.json: {id: text}, the game's own). Every script comes back as it
// was; with every section written anew, each command keeps its frame.
import { readFileSync } from "node:fs";
import assert from "node:assert";
import * as m from "./model.ts";

const frames = (s) => s.sections.map((x) => [x.cmds.map((c) => [c.name, ...c.args, c.at]), x.stop && [x.stop.name, ...x.stop.args], x.end, /^(Wait|End)/.test(x.stop?.name) || x.paceOut]);

// The game's clock, by hand: Tackle's second part.
const t = m.parse(`variant @v0
@v0:
    CameraToView 1 11 16 0 8
    WaitUntilIdle 0
    MovePokemon 14 2 4096 0 4 1 1
    LoadParticles 195
    ParticleEffect 195 0 11 8 8192 0 0 4096 4096 4096 4096
    FramePacing 0
    PlaySoundEffect 1437 1 16 0 0 120 0 0 0
    PlaySoundEffect 1424 2 16 8 -300 115 0 0 0
    FramePacing 1
    WaitFrames 10
    FadePokemon 16 1 0 4 0 0
    WaitUntilIdle 3
    EndScript`);
assert.deepEqual(t.sections[1].cmds.map((c) => c.at), [0, 1, 3, 4, 4, 16]);
assert.equal(t.sections[1].end, 17);

if (process.argv[2]) {
  const all = JSON.parse(readFileSync(process.argv[2], "utf8"));
  let n = 0;
  for (const [id, text] of Object.entries(all)) {
    const s = m.parse(text);
    assert.equal(m.text(s), text, `script ${id}`);
    const again = m.parse(m.text({ ...s, sections: s.sections.map((x) => ({ ...x, raw: null })) }));
    assert.deepEqual(frames(again), frames(s), `script ${id} written anew`);
    // A command dragged about lands where asked, and back.
    const sec = s.sections.find((x) => x.cmds.length > 1);
    if (sec) {
      const c = sec.cmds[sec.cmds.length - 1];
      const moved = m.move(s, c.id, 7);
      const read = m.parse(m.text(moved));
      assert.deepEqual(frames(read), frames(moved), `script ${id} with a command moved`);
    }
    // Every command has its own line, which names it.
    const lines = m.text(s).split("\n");
    const at = m.lineNumbers(s);
    for (const x of s.sections) for (const c of [...x.cmds, ...(x.stop ? [x.stop] : [])]) assert.ok(lines[at.get(c.id) - 1]?.trim().startsWith(c.name), `script ${id}: the line of ${c.name}`);
    // A wait put in, and taken out again.
    if (sec) {
      const [w, stop] = m.addWait(s, sec.id, 0, "0");
      assert.deepEqual(frames(m.parse(m.text(w))), frames(w), `script ${id} with a wait`);
      const back = m.removeWait(w, stop);
      assert.deepEqual(frames(m.parse(m.text(back))), frames(back), `script ${id} without it`);
      assert.equal(back.sections.length, s.sections.length);
    }
    for (let v = 0; v < Math.max(1, m.variants(s).length); v++) assert.ok(m.path(s, v).length, `script ${id}: variant ${v}`);
    n++;
  }
  console.log(`${n} animations come back`);
}
console.log("ok");
