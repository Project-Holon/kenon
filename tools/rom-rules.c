/*
 * Runs core/rom/rules.c on the PC: tools/rom-code.py stops when a rule does
 * not do here what it does in eidos.
 */
#include <stdio.h>
#include <string.h>

#include "../core/rom/rules.c"

#define COUNT(rows) (sizeof rows / sizeof *rows)

static u8 event[32];
static s32 written, told[9], tag, cells[4];
static int asked;

s32 StateRead(u32 state, s32 sub, int mon) { return 1000 * state + sub; }
int StateWrite(u32 state, s32 sub, int mon, s32 value) { written = value; return state != 9; }
s32 StoreRead(u32 name, s32 key) { return cells[name + key]; }
int StoreWrite(u32 name, s32 key, s32 value) { cells[name + key] = value; return 1; }
void MessageAdd(u32 text, const s32 *values) { memcpy(told, values, sizeof told); }
const struct Mods *mods;
u32 MessageAsk(u32 text, const s32 *values, u32 number) { MessageAdd(text, values); tag = number; return ++asked; }
u32 StatePersonality(s32 sub, int mon) { return sub; }
int MoveAdd(u32 kind, u32 personality, u32 box, u32 slot) { return 1; }
int GiftAdd(u32 at) { return 1; }
void *SaveBlock(u32 block) { return 0; }
u32 MYITEM_SAVEDATA_AddItem(void *bag, u32 item, u32 count, u32 heap) { return 1; }
struct Battle battle;

enum { FIVE, MINUS_SEVEN, ZERO, S16_FIELD, S8_FIELD, U16_FIELD, SUM, QUOTIENT, BY_ZERO, REST, STATE, CELL_1, IN_TABLE, NOT_IN_TABLE, FALSE_AND, FIRST, SECOND, HUGE, TWICE };
static const struct Node nodes[] = {
    [FIVE] = {OP_NUMBER, 0, 0, 5},
    [MINUS_SEVEN] = {OP_NUMBER, 0, 0, -7},
    [ZERO] = {OP_NUMBER, 0, 0, 0},
    [S16_FIELD] = {OP_EVENT, 2 | FIELD_SIGNED, 0, 12},
    [S8_FIELD] = {OP_EVENT, 1 | FIELD_SIGNED, 0, 17},
    [U16_FIELD] = {OP_EVENT, 2, 0, 12},
    [SUM] = {OP_ADD, 0, FIVE, MINUS_SEVEN},
    [QUOTIENT] = {OP_DIV, 0, MINUS_SEVEN, FIVE},
    [BY_ZERO] = {OP_DIV, 0, FIVE, ZERO},
    [REST] = {OP_MOD, 0, MINUS_SEVEN, FIVE},
    [STATE] = {OP_STATE, 3, FIVE, 0},
    [CELL_1] = {OP_CELL, 0, NO_NODE, 1},
    [IN_TABLE] = {OP_TABLE, 0, FIVE, 0},
    [NOT_IN_TABLE] = {OP_TABLE, 0, ZERO, 0},
    [FALSE_AND] = {OP_AND, 0, ZERO, HUGE},
    [FIRST] = {OP_VALUE, 0, SUM, 0},
    [SECOND] = {OP_VALUE, 0, STATE, 0},
    [HUGE] = {OP_NUMBER, 0, 0, 0x7FFFFFFF},
    [TWICE] = {OP_ADD, 0, HUGE, HUGE},
};
static struct Step steps[4];
static const struct Rule rules[] = {{7, 0, 1}, {8, 0, 2}, {9, 0, 3}};
static const struct RuleTable tables[] = {{0, 2, 77}};
static const struct RuleValue values[] = {{-3, 1}, {5, 55}};
const struct Kenon kenon = {.rules = rules, .ruleCount = COUNT(rules), .ruleSteps = steps, .ruleNodes = nodes, .ruleTables = tables, .ruleValues = values};

static int wrong;
#define SAME(a, b) do { long x = (a), y = (b); if (x != y) { printf("rules.c, test line %d: %ld, not %ld\n", __LINE__, x, y); wrong = 1; } } while (0)

static s32 Value(u32 node)
{
    struct Run run = {event};
    s32 out = 12345;

    SAME(Eval(&run, node, &out), 1);
    return out;
}

/* Every byte beside a written field stays. */
static void Field_(u32 at, u32 size, u32 node, s32 value)
{
    u32 i, bytes = size & ~FIELD_SIGNED;

    memset(event, 0x5A, sizeof event);
    steps[0] = (struct Step){ACT_SET, TO_EVENT, size, 0, node, NO_NODE, at};
    Fire(7, event, sizeof event);
    SAME(Field(event + at, size), value);
    for (i = 8; i < sizeof event; i++) {
        if (i < at || i >= at + bytes) {
            SAME(event[i], 0x5A);
        }
    }
}

int main(void)
{
    SAME(Value(SUM), -2);
    SAME(Value(QUOTIENT), -1);
    SAME(Value(BY_ZERO), 0);
    SAME(Value(REST), -2);
    SAME(Value(STATE), 3005);
    SAME(Value(IN_TABLE), 55);
    SAME(Value(NOT_IN_TABLE), 77);
    SAME(Value(FALSE_AND), 0);
    SAME(Value(TWICE), -2);
    cells[1] = 9;
    SAME(Value(CELL_1), 9);

    Field_(17, 1, FIVE, 5);
    Field_(17, 1 | FIELD_SIGNED, MINUS_SEVEN, -7);
    SAME(Value(S8_FIELD), -7);
    Field_(12, 2, FIVE, 5);
    Field_(12, 2 | FIELD_SIGNED, MINUS_SEVEN, -7);
    SAME(Value(S16_FIELD), -7);
    SAME(Value(U16_FIELD), 65529);
    Field_(14, 2 | FIELD_SIGNED, FIVE, 5);
    Field_(16, 4, MINUS_SEVEN, -7);
    Field_(16, 4 | FIELD_SIGNED, MINUS_SEVEN, -7);

    /* A condition that does not hold ends the rule. */
    steps[0] = (struct Step){ACT_WHEN, 0, 0, 0, ZERO, NO_NODE, 0};
    steps[1] = (struct Step){ACT_REFUSE, 0, 0, 0, NO_NODE, NO_NODE, 0};
    SAME(Fire(8, event, sizeof event), 0);
    steps[0].value = FIVE;
    SAME(Fire(8, event, sizeof event), 1);
    SAME(Fire(6, event, sizeof event), 0);
    SAME(Wants(8), 1);
    SAME(Wants(6), 0);

    /* So does an action that did not work. Then the rule refuses nothing. */
    steps[0] = (struct Step){ACT_ADD, TO_CELL, 0, 0, FIVE, NO_NODE, 1};
    steps[1] = (struct Step){ACT_REFUSE, 0, 0, 0, NO_NODE, NO_NODE, 0};
    steps[2] = (struct Step){ACT_SUB, TO_STATE, 0, 9, FIVE, NO_NODE, 0};
    SAME(Fire(9, event, sizeof event), 0);
    SAME(cells[1], 14);
    SAME(written, 8995);

    steps[0] = (struct Step){ACT_ASK, 0, 2, 0, FIRST, FIVE, 0};
    Fire(7, event, sizeof event);
    SAME(asked, 1);
    SAME(tag, 5);
    SAME(told[0], -2);
    SAME(told[1], 3005);
    return wrong;
}
