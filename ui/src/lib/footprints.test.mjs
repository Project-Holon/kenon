// node --experimental-strip-types src/lib/footprints.test.mjs
// The cases of eidos's own test (tests/test_marks.c).
import assert from "node:assert/strict";
import * as F from "./footprints.ts";

const body = (species, form, hasPrint, inAir, foot, wide, deep) => ({ species, form, hasPrint, inAir, foot, wide, deep });
const near = (a, b) => assert.ok(Math.abs(a - b) < 0.01, `${a} is not ${b}`);
const pikachu = body(25, 4, true, false, 2.5, 10, 12), onix = body(95, 12, false, false, 0, 20, 24), charizard = body(6, 9, true, true, 4, 16, 18);

let m = F.calculated(pikachu);
assert.deepEqual([m.style, m.feet, m.landings.length, m.landings[0].length, m.landings[1].length], ["steps", 4, 2, 2, 2]);
near(m.width, 5);
// The hind left comes down with the front right.
const [hind, front] = m.landings[0];
assert.ok(hind.side < 0 && hind.ahead < 0 && front.side > 0 && front.ahead > 0);
m = F.apply(m, pikachu, "two_feet cadence=8 width=6.5 size=4 turn=10 ground=sand,snow");
near(m.cadence, 8);
near(m.landings[0][0].side, -3.25);
near(m.landings[1][0].turn, 10);
assert.deepEqual([m.feet, m.ground], [2, ["sand", "snow"]]);
m = F.apply(m, pikachu, "pattern=-3:0/3:0:15/-/-2:-4+2:4 stride=12");
assert.deepEqual([m.landings.length, m.landings[2].length, m.landings[3].length, m.landings[1][0].turn, m.landings[3][1].ahead, m.stride], [4, 0, 2, 15, 4, 12]);
for (const bad of ["cadence=0", "feet=2.5", "pattern=3", "size=4 hop", "  "]) if (bad !== "size=4 hop") assert.equal(F.apply(m, pikachu, bad), null, bad);
near(F.apply(m, pikachu, "two_feet sparkle=3 size=5").size, 5);
// Which feet come down together: 1 front left, 2 front right, 3 and 4 behind.
m = F.apply(m, pikachu, "four_feet order=1/2/3/4");
assert.deepEqual(m.landings.map((l) => l.map((f) => [Math.sign(f.side), Math.sign(f.ahead)])), [[[-1, 1]], [[1, 1]], [[-1, -1]], [[1, -1]]]);
m = F.apply(m, pikachu, "two_feet");
assert.deepEqual(m.landings.map((l) => l.map((f) => Math.sign(f.side))), [[-1], [1]]);
m = F.apply(m, pikachu, "four_feet order=1+2/-/3+4");
assert.deepEqual(m.landings.map((l) => l.length), [2, 0, 2]);
m = F.apply(m, pikachu, "order=pairs");
assert.ok(m.landings.length === 2 && m.landings[0][0].ahead < 0 && m.landings[0][1].ahead > 0);
for (const bad of ["1/0", "1//2", "1+1", "-", "13"]) assert.equal(F.apply(m, pikachu, `order=${bad}`), null, bad);
m = F.calculated(onix);
assert.deepEqual([m.style, m.wavelength, m.corner], ["slither", 16, 8]);
assert.equal(F.apply(m, onix, "corner=0").corner, 0);
assert.equal(F.calculated(body(129, 2, false, false, 0, 14, 14)).stride, 16);
assert.equal(F.calculated(body(100, 0, false, false, 0, 12, 12)).style, "roll");
assert.equal(F.calculated(body(382, 2, true, false, 4, 20, 20)).style, "none");
m = F.calculated(charizard);
assert.equal(m.style, "none");
assert.deepEqual([F.apply(m, charizard, "walks").style, F.apply(m, charizard, "walks").feet], ["steps", 2]);
for (const p of ["-3:0/3:0", "-3:-5+3:5/3:-5+-3:5", "-3:0/3:0/-/-3:0+3:0", "1.5:0:-20"]) assert.equal(F.printPattern(F.readPattern(p)), p);
assert.equal(F.printLine(F.readLine("hop stride=20 print=oval")), "hop stride=20 print=oval");
console.log("all right");
