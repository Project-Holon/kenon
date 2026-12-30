/*
 * part: rules gimmicks
 * item.use and what heals outside a battle, as eidos's sdk/mod_event_items.c.
 */
#include "rules.h"

#define PARTY 0x1A
#define HEAP 3

enum { MOVE = 0x36, PP = 0x3A, MAX_PP = 0x42, HP = 0xA0, MAX_HP = 0xA1, STATUS = 0x9D, IS_EGG = 0x4C };
enum { FROM_ITEM = 0, FROM_POWER = 4, FROM_SCRIPT = 5 };
enum { BY_ITEM = 0, BY_HEAL = 2 }; /* heal.hp and mon.cure */
enum { HEAL_SCRIPT = 1, HEAL_POWER = 2 };
#define TO_THE_MOST 0x7F
/* An item's values: what makes it a Revive, and how much it heals. */
enum { REVIVES = 26, REVIVES_FULL, RAISES_LEVEL, AMOUNT = 58 };

struct PokemonParam;
struct Party;

extern u32 POKEPARTY_GetCount(const struct Party *party);
extern struct PokemonParam *POKEPARTY_GetMember(struct Party *party, u32 slot);
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 arg);
extern void POKE_TOOL_SetPartyValue(struct PokemonParam *mon, u32 field, u32 value);
extern void POKE_TOOL_HealParty(struct Party *party);
extern u32 GPOWER_UseHpRestore(struct Party *party);
extern u32 FILE_UTIL_GetItemParam(u32 item, u32 what, u32 heap);
extern int PLIST_DEMO_CheckItemUsable(struct PokemonParam *mon, u32 item, int slot, u32 heap);
extern void PLIST_DEMO_RestoreHp(struct PokemonParam *mon, u32 hp, u32 most, u32 amount);

extern u16 SCRCMD_WORK_GetScriptId(void *work);
extern u32 POKE_TOOL_RestorePP(struct PokemonParam *mon, u32 slot, u32 amount);

static struct PokemonParam *checked;

u32 HealedHp(u32 most, u32 amount)
{
    u32 part = amount == 0xFE ? most / 2 : amount == 0xFD ? most / 4 : amount == 0xFF ? most : amount;

    return part == 0 ? 1 : part > most ? most : part;
}

void NameInParty(struct MonRef *ref, struct PokemonParam *mon)
{
    struct Party *party = SaveBlock(PARTY);
    u32 i;

    for (i = 0; i < POKEPARTY_GetCount(party); i++) {
        if (POKEPARTY_GetMember(party, i) == mon) {
            ref->place = MON_PARTY;
            ref->slot = i;
        }
    }
}

static int Revive(struct PokemonParam *mon, u32 hp, u32 item, u32 source)
{
    struct Event_mon_revive e = {{0}};

    NameInParty(&e.mon, mon);
    e.max_hp = POKE_TOOL_GetPartyValue(mon, MAX_HP, 0);
    e.hp = HealedHp(e.max_hp, hp);
    e.item = item;
    e.source = source;
    return Fire(EVENT_mon_revive, &e, sizeof e);
}

/* Whether an item cures the status. */
static int Cures(u32 item, u32 status)
{
    /* paralysis, sleep, freeze, burn, poison */
    static const u8 what[] = {22, 18, 21, 20, 19};

    return status != 0 && status <= sizeof what && FILE_UTIL_GetItemParam(item, what[status - 1], HEAP) != 0;
}

/* 1 when it is refused. */
static int Cure(struct PokemonParam *mon, u32 status, u32 item, u32 source)
{
    struct Event_mon_cure e = {{0}};

    NameInParty(&e.mon, mon);
    e.status = status;
    e.source = source;
    e.item = item;
    return Fire(EVENT_mon_cure, &e, sizeof e);
}

/* The amount a rule leaves of it, 0 when it is refused. */
static u32 HealHp(struct PokemonParam *mon, u32 hp, u32 most, u32 amount, u32 source)
{
    struct Event_heal_hp e = {{0}};

    NameInParty(&e.mon, mon);
    e.hp = hp;
    e.max_hp = most;
    e.amount = amount;
    e.source = source;
    return Fire(EVENT_heal_hp, &e, sizeof e) ? 0 : e.amount;
}

/* wraps: ov091 PLIST_DEMO_CheckItemUsable */
int around_PLIST_DEMO_CheckItemUsable(struct PokemonParam *mon, u32 item, int slot, u32 heap)
{
    struct Event_item_use e = {{0}};

    NameInParty(&e.target, mon);
    e.item = item;
    if (Fire(EVENT_item_use, &e, sizeof e)) {
        return 0;
    }
    if (bw_gimmick_item(item)) {
        u32 gimmicks = POKE_TOOL_GetPartyValue(mon, GIMMICKS, 0);

        return POKE_TOOL_GetPartyValue(mon, IS_EGG, 0) == 0 && bw_gimmick_item_apply(item, gimmicks) != gimmicks;
    }
    checked = 0;
    if (POKE_TOOL_GetPartyValue(mon, HP, 0) == 0 && FILE_UTIL_GetItemParam(item, RAISES_LEVEL, HEAP) == 0 &&
        (FILE_UTIL_GetItemParam(item, REVIVES, HEAP) != 0 || FILE_UTIL_GetItemParam(item, REVIVES_FULL, HEAP) != 0)) {
        if (Revive(mon, FILE_UTIL_GetItemParam(item, AMOUNT, HEAP), item, FROM_ITEM)) {
            return 0;
        }
        checked = mon;
    }
    if (POKE_TOOL_GetPartyValue(mon, HP, 0) != 0) {
        u32 status = POKE_TOOL_GetPartyValue(mon, STATUS, 0);

        if (Cures(item, status) && Cure(mon, status, item, BY_ITEM)) {
            return 0;
        }
    }
    return PLIST_DEMO_CheckItemUsable(mon, item, slot, heap);
}

/* Sacred Ash heals without the question above. */
/* wraps: ov091 PLIST_DEMO_RestoreHp */
void around_PLIST_DEMO_RestoreHp(struct PokemonParam *mon, u32 hp, u32 most, u32 amount)
{
    if (hp == 0) {
        if (checked == mon || !Revive(mon, amount, 0, FROM_ITEM)) {
            PLIST_DEMO_RestoreHp(mon, hp, most, amount);
        }
    } else if (Wants(EVENT_heal_hp)) {
        u32 heals = HealHp(mon, hp, most, HealedHp(most, amount), BY_ITEM);

        if (heals != 0) {
            POKE_TOOL_SetPartyValue(mon, HP, hp + heals > most ? most : hp + heals);
        }
    } else {
        PLIST_DEMO_RestoreHp(mon, hp, most, amount);
    }
}

/* wraps: ov091 POKE_TOOL_RestorePP */
u32 around_POKE_TOOL_RestorePP(struct PokemonParam *mon, u32 slot, u32 amount)
{
    if (slot < 4 && Wants(EVENT_mon_pp)) {
        struct Event_mon_pp e = {{0}};

        NameInParty(&e.mon, mon);
        e.slot = slot;
        e.source = BY_ITEM;
        e.move = POKE_TOOL_GetPartyValue(mon, MOVE + slot, 0);
        e.amount = amount == TO_THE_MOST ? POKE_TOOL_GetPartyValue(mon, MAX_PP + slot, 0) - POKE_TOOL_GetPartyValue(mon, PP + slot, 0) : amount;
        if (Fire(EVENT_mon_pp, &e, sizeof e)) {
            return 0;
        }
        amount = e.amount >= TO_THE_MOST ? TO_THE_MOST - 1 : e.amount;
    }
    return POKE_TOOL_RestorePP(mon, slot, amount);
}

/* Heals everyone, then lets the refused ones be as they were. */
static u32 Heal(struct Party *party, u32 (*heal)(struct Party *), u32 source)
{
    u32 count = POKEPARTY_GetCount(party), i, status[6], out;
    u16 hp[6];

    for (i = 0; i < count; i++) {
        hp[i] = POKE_TOOL_GetPartyValue(POKEPARTY_GetMember(party, i), HP, 0);
        status[i] = POKE_TOOL_GetPartyValue(POKEPARTY_GetMember(party, i), STATUS, 0);
    }
    out = heal(party);
    for (i = 0; i < count; i++) {
        struct PokemonParam *mon = POKEPARTY_GetMember(party, i);
        u32 now = POKE_TOOL_GetPartyValue(mon, HP, 0);

        if (hp[i] == 0) {
            if (now != 0 && Revive(mon, now, 0, source)) {
                POKE_TOOL_SetPartyValue(mon, HP, 0);
                POKE_TOOL_SetPartyValue(mon, STATUS, status[i]);
            }
            continue;
        }
        if (now > hp[i]) {
            u32 to = hp[i] + HealHp(mon, hp[i], POKE_TOOL_GetPartyValue(mon, MAX_HP, 0), now - hp[i], BY_HEAL);

            if (to != now) {
                POKE_TOOL_SetPartyValue(mon, HP, to < now ? to : now);
            }
        }
        if (status[i] != 0 && POKE_TOOL_GetPartyValue(mon, STATUS, 0) == 0 && Cure(mon, status[i], 0, BY_HEAL)) {
            POKE_TOOL_SetPartyValue(mon, STATUS, status[i]);
        }
    }
    return out;
}

static u32 HealAll(struct Party *party)
{
    POKE_TOOL_HealParty(party);
    return 0;
}

/* 1 when the whole heal is refused. */
static int Heals(struct Party *party, u32 source, u32 script)
{
    struct Event_heal e = {{0}};

    e.source = source;
    e.mask = (1 << POKEPARTY_GetCount(party)) - 1;
    e.script_id = script;
    return Fire(EVENT_heal, &e, sizeof e);
}

/* reads: heal mask */
/* wraps: ov010 SCRCMD_PROC_HealParty */
int around_SCRCMD_PROC_HealParty(void *script, void *work)
{
    struct Party *party = SaveBlock(PARTY);

    if (!Heals(party, HEAL_SCRIPT, SCRCMD_WORK_GetScriptId(work))) {
        Heal(party, HealAll, FROM_SCRIPT);
    }
    return 0;
}

#define NO_ONE 0xFF

/* wraps: ov083 GPOWER_UseHpRestore */
u32 around_GPOWER_UseHpRestore(struct Party *party)
{
    return Heals(party, HEAL_POWER, 0) ? NO_ONE : Heal(party, GPOWER_UseHpRestore, FROM_POWER);
}
