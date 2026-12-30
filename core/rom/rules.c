/*
 * part: rules
 * A mod's rules. kenon reads the rule files at the export (romrules.rs), and
 * the ROM has their steps. They run as in eidos (sdk/mod_rule): 256 steps at
 * most, a division by 0 gives 0, and what cannot be read is 0.
 */
#include "mods.h"

#define STEPS 256
#define BAG 0x19
#define HEAP 3

extern u32 MYITEM_SAVEDATA_AddItem(void *bag, u32 item, u32 count, u32 heap);

struct Run {
    void *event;
    u32 steps;
    int refused;
};

static s32 Field(const u8 *at, u32 more)
{
    if (more & FIELD_MON) {
        return MON(at[4], at[5], at[6], at[7]);
    }
    switch (more) {
    case 1:
        return at[0];
    case 1 | FIELD_SIGNED:
        return (s8)at[0];
    case 2:
        return *(const u16 *)at;
    case 2 | FIELD_SIGNED:
        return *(const s16 *)at;
    }
    return *(const s32 *)at;
}

static s32 TableRead(const struct RuleTable *t, s32 key)
{
    u32 from = t->first, to = from + t->count;

    while (from < to) {
        u32 middle = (from + to) / 2;
        const struct RuleValue *v = &kenon.ruleValues[middle];

        if (v->key == key) {
            return v->value;
        }
        if (v->key < key) {
            from = middle + 1;
        } else {
            to = middle;
        }
    }
    return t->other;
}

static s32 SettingRead(const struct RuleSetting *s)
{
    return StoreRead(s->name, 0) ^ s->start;
}

/* 0 when the steps ran out. */
static int Eval(struct Run *run, u32 index, s32 *out)
{
    const struct Node *n = &kenon.ruleNodes[index];
    s32 a = 0, b;

    if (run->steps++ >= STEPS) {
        return 0;
    }
    if (n->op != OP_NUMBER && n->op != OP_EVENT && n->left != NO_NODE && !Eval(run, n->left, &a)) {
        return 0;
    }
    switch (n->op) {
    case OP_NUMBER:
        *out = n->value;
        return 1;
    case OP_EVENT:
        *out = Field((const u8 *)run->event + n->value, n->more);
        return 1;
    case OP_STATE:
        *out = StateRead(n->more, a, n->value);
        return 1;
    case OP_CELL:
        *out = StoreRead(n->value, a);
        return 1;
    case OP_SETTING:
        *out = SettingRead(&kenon.ruleSettings[n->value]);
        return 1;
    case OP_TABLE:
        *out = TableRead(&kenon.ruleTables[n->value], a);
        return 1;
    case OP_NEG:
        *out = 0u - (u32)a;
        return 1;
    case OP_VALUE:
        *out = a;
        return 1;
    case OP_NOT:
        *out = a == 0;
        return 1;
    case OP_AND:
    case OP_OR:
        if ((a != 0) == (n->op == OP_OR)) {
            *out = a != 0;
            return 1;
        }
        break;
    }
    if (!Eval(run, n->value, &b)) {
        return 0;
    }
    switch (n->op) {
    case OP_ADD:
        *out = (u32)a + (u32)b;
        break;
    case OP_SUB:
        *out = (u32)a - (u32)b;
        break;
    case OP_MUL:
        *out = (u32)a * (u32)b;
        break;
    case OP_DIV:
        *out = b == 0 ? 0 : b == -1 ? (s32)(0u - (u32)a) : a / b;
        break;
    case OP_MOD:
        *out = b == 0 || b == -1 ? 0 : a % b;
        break;
    case OP_EQ:
        *out = a == b;
        break;
    case OP_NE:
        *out = a != b;
        break;
    case OP_LT:
        *out = a < b;
        break;
    case OP_LE:
        *out = a <= b;
        break;
    case OP_GT:
        *out = a > b;
        break;
    case OP_GE:
        *out = a >= b;
        break;
    default: /* OP_AND, OP_OR */
        *out = b != 0;
        break;
    }
    return 1;
}

static int Write(struct Run *run, const struct Step *s, s32 sub, s32 value)
{
    u8 *at = (u8 *)run->event + s->at;
    u32 size = s->size & ~FIELD_SIGNED;

    switch (s->to) {
    case TO_EVENT:
        if (size == 1) {
            *at = value;
        } else if (size == 2) {
            *(u16 *)at = value;
        } else {
            *(s32 *)at = value;
        }
        return 1;
    case TO_STATE:
        return StateWrite(s->state, sub, s->at, value);
    }
    return StoreWrite(s->at, sub, value);
}

static s32 Read(struct Run *run, const struct Step *s, s32 sub)
{
    switch (s->to) {
    case TO_EVENT:
        return Field((const u8 *)run->event + s->at, s->size);
    case TO_STATE:
        return StateRead(s->state, sub, s->at);
    }
    return StoreRead(s->at, sub);
}

static int Tell(struct Run *run, const struct Step *s, s32 tag)
{
    s32 values[9] = {0};
    u32 i;

    for (i = 0; i < s->size; i++) {
        if (!Eval(run, s->value + i, &values[i])) {
            return 0;
        }
    }
    if (s->op == ACT_ASK) {
        MessageAsk(s->at, values, tag);
    } else {
        MessageAdd(s->at, values);
    }
    return 1;
}

static int InCode(struct Run *run, const struct Step *s)
{
    s32 values[DO_MOST] = {0};
    u32 i;

    for (i = 0; i < s->size; i++) {
        if (!Eval(run, s->value + i, &values[i])) {
            return 0;
        }
    }
    return battle.code != 0 && battle.code->act(s->state, values, s->size);
}

/* 1 when the rule refused. One that cannot go on does not. */
static int RunRule(const struct Rule *rule, void *event)
{
    struct Run run = {event};
    const struct Step *s = kenon.ruleSteps + rule->first, *end = s + rule->count;
    s32 value = 0, sub = 0;

    for (; s < end; s++) {
        if (s->op == ACT_WHEN) {
            if (!Eval(&run, s->value, &value) || value == 0) {
                return 0;
            }
            continue;
        }
        sub = 0;
        if (run.steps++ >= STEPS || (s->sub != NO_NODE && !Eval(&run, s->sub, &sub)) ||
            (s->op != ACT_MESSAGE && s->op != ACT_ASK && s->op != ACT_BATTLE && s->value != NO_NODE && !Eval(&run, s->value, &value))) {
            return 0;
        }
        switch (s->op) {
        case ACT_REFUSE:
            run.refused = 1;
            break;
        case ACT_MESSAGE:
        case ACT_ASK:
            if (!Tell(&run, s, sub)) {
                return 0;
            }
            break;
        case ACT_BATTLE:
            if (!InCode(&run, s)) {
                return 0;
            }
            break;
        case ACT_GIVE:
            if (value <= 0 || value > 0xFFFF || sub <= 0 || sub > 0xFFFF || !MYITEM_SAVEDATA_AddItem(SaveBlock(BAG), value, sub, HEAP)) {
                return 0;
            }
            break;
        case ACT_GIFT:
            if (!GiftAdd(s->at)) {
                return 0;
            }
            break;
        case ACT_RELEASE:
        case ACT_BOX:
            if (!MoveAdd(s->op, StatePersonality(value, s->at), sub, 0)) {
                return 0;
            }
            break;
        case ACT_WITHDRAW:
            if (!MoveAdd(s->op, 0, value, sub)) {
                return 0;
            }
            break;
        case ACT_ADD:
            value = (u32)Read(&run, s, sub) + (u32)value;
            goto write;
        case ACT_SUB:
            value = (u32)Read(&run, s, sub) - (u32)value;
            goto write;
        case ACT_SET:
        write:
            if (!Write(&run, s, sub, value)) {
                return 0;
            }
            break;
        }
    }
    return run.refused;
}

int Wants(u32 kind)
{
    u32 i;

    for (i = 0; i < kenon.ruleCount; i++) {
        if (kenon.rules[i].event == kind) {
            return 1;
        }
    }
    return mods != 0 && mods->wants(kind);
}

int Fire(u32 kind, void *event, u32 size)
{
    struct EventHead *head = event;
    u32 i;
    int refused = 0;

    head->kind = kind;
    head->size = size;
    for (i = 0; i < kenon.ruleCount; i++) {
        if (kenon.rules[i].event == kind) {
            refused |= RunRule(&kenon.rules[i], event);
        }
    }
    if (mods != 0) {
        refused |= mods->event(kind, event);
    }
    return refused;
}
