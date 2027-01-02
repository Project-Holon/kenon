// node --experimental-strip-types src/lib/easy/easy.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as R from "./rule.ts";
import * as T from "./table.ts";

const api = JSON.parse(readFileSync(new URL("../moddocs/api.json", import.meta.url), "utf8"));
const rules = api.recipes.map((r) => r.rule ?? r.code).filter((t) => typeof t === "string" && t.startsWith("language"));
let parts = 0, known = 0;
for (const text of rules) {
  for (const row of R.read(text)) {
    if (row.kind === "when") {
      row.parts.forEach((p, i) => {
        parts++;
        if (!p.cond) return console.log("text:", p.text.slice(0, 70));
        known++;
        // Written back, a part that was not changed is the same text.
        assert.equal(R.printCond(p.cond), p.text);
        assert.equal(R.setCond(text, row.line, i, p.cond), text);
        // One part changed: every other line and part stays.
        const other = R.setCond(text, row.line, i, { ...p.cond, right: { a: { k: "num", v: 123 } } });
        assert.equal(other.split("\n").filter((l, n) => l !== text.split("\n")[n]).length, 1);
      });
    } else {
      parts++;
      if (!row.action) { console.log("text:", row.text); continue; }
      known++;
      assert.equal(R.setAction(text, row.line, row.action), text);
    }
  }
}
console.log(`${rules.length} rules, ${known} of ${parts} parts known`);

const odd = 'language 1\r\n# mine\r\nrule a on mon.exp\r\n  when level[event.mon]>=table.caps[badges]   &&   (badges == 1) # cap\r\n\tdo set event.amount -1 # none\r\n';
const [w, d] = R.read(odd);
assert.equal(w.parts.length, 2);
assert.equal(w.parts[1].cond, null);
assert.deepEqual(d.action.value, { a: { k: "num", v: -1 } });
assert.equal(R.removeCond(odd, 3, 0), odd.replace("level[event.mon]>=table.caps[badges]   &&   ", ""));
assert.equal(R.setAction(odd, 4, { do: "refuse" }), odd.replace("set event.amount -1", "refuse"));
assert.equal(R.removeAction(odd, 4).split("\r\n")[4], "\t # none");
assert.equal(R.read("when a == 1 || b == 2")[0].parts.length, 1);
const fresh = "language 1\nrule x on mon.exp\n    # when <condition>\n    # do <action>\n";
const c = { left: { a: { k: "game", name: "badges" } }, cmp: "==", right: { a: { k: "num", v: 0 } } };
const both = R.addAction(R.addCond(fresh, c), { do: "refuse" });
assert.equal(both, "language 1\nrule x on mon.exp\n    when badges == 0\n    do refuse\n");
assert.equal(R.addCond(both, c).split("\n")[3], "    when badges == 0");
assert.equal(R.moveAction(R.addAction(both, { do: "message", text: 'a "#b' }), 3, 1).split("\n")[3], '    do message "a b"');
assert.equal(R.eventOf(fresh), "mon.exp");

const table = "# caps\n0 = 12\n0x1 = 20     # first\ndefault = 100\n";
assert.equal(T.read(table).rows[1].key, 1);
assert.equal(T.setRow(table, 2, 1, "21"), table.replace("20", "21"));
assert.equal(T.setRow(table, 2, 5, "20"), table.replace("0x1", "5"));
assert.equal(T.setFallback(table, "90"), table.replace("100", "90"));
assert.equal(T.addRow(table, 3, "4"), table + "3 = 4\n");
assert.equal(T.removeRow(table, 1), table.replace("0 = 12\n", ""));
const kinds = T.setKinds(table, "species", "yesno");
assert.deepEqual([T.read(kinds).key, T.read(kinds).value, T.read(kinds).rows.length], ["species", "yesno", 2]);
assert.equal(T.setKinds(kinds, "number", "number").split("\n").length, kinds.split("\n").length);
assert.equal(T.setKinds("# key = value\n", "move", "number"), "# kenon: keys are move, values are number\n");
console.log("all right");

// Every event, field and value a rule can use has a name here, and no name
// stands for one that does not exist.
const { listed, CHOICES, LISTS } = await import("./names.ts");
const fields = new Set();
for (const e of api.events) {
  assert.ok(listed.events[e.name], `event ${e.name}`);
  for (const p of e.payload) {
    if (!p.ruleKind || /^(pad|reserved)|_pad$/.test(p.name)) continue;
    fields.add(p.name).add(`${e.name}.${p.name}`);
    assert.ok(listed.fields[`${e.name}.${p.name}`] ?? listed.fields[p.name], `field ${e.name}.${p.name}`);
  }
}
const states = new Set(api.state.map((s) => s.name));
for (const s of states) assert.ok(listed.states[s], `state ${s}`);
for (const s of Object.keys(listed.states)) assert.ok(states.has(s), `no state ${s}`);
for (const f of Object.keys(listed.fields)) if (!fields.has(f)) console.log("unused field name:", f);
for (const e of Object.keys(listed.events)) assert.ok(api.events.some((x) => x.name === e), `no event ${e}`);
const kinds2 = new Set([...LISTS, ...Object.keys(CHOICES), "number", "mon"]);
for (const [, k, of] of [...Object.values(listed.fields), ...Object.values(listed.states)]) for (const x of [k, of]) assert.ok(x === undefined || kinds2.has(x), `kind ${x}`);
console.log("names all right");

// Messages with names in them.
const said = "{mon:event.mon} can't be cured by {item:event.item}!";
const bits = R.readMessage(said);
assert.deepEqual(bits.map((p) => p.t), ["text", "name", "text", "name", "text"]);
for (const t of [said, "plain", "", "a {{b} {odd:x} {move:", "{number:level[event.mon] + 1}{type:3}"]) assert.equal(R.printMessage(R.readMessage(t)), t);
const quiet = "language 1\nrule a on mon.cure\n    do refuse quiet\n";
assert.deepEqual(R.read(quiet)[0].action, { do: "refuse", quiet: true });
assert.equal(R.setAction(quiet, 2, { do: "refuse" }), quiet.replace(" quiet", ""));
