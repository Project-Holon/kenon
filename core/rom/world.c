/*
 * part: rules
 * What happens in the field: encounter.slot, encounter.static,
 * encounter.trainer, trainer.spotted, npc.talk, field.move, menu.open, pc.open
 * and game.cleared, as eidos's sdk/mod_event_field.c and mod_event_v6.c.
 */
#include "rules.h"

struct BattleSetup {
    u32 trainer; /* 0 wild */
    u32 rule;
    u8 spare08[0x10];
    u16 song; /* 0x18 */
};
struct FieldEncount {
    struct FieldMap *map;
};
struct FieldMap;
struct GameEvent;
struct GameSystem;
struct Mmdl;
struct Party;

extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 more);
extern void POKE_TOOL_SetPartyValue(struct PokemonParam *mon, u32 field, u32 value);
extern struct PokemonParam *POKEPARTY_GetMember(struct Party *party, u32 slot);
extern u32 POKEPARTY_GetCount(const struct Party *party);

enum { SPECIES = 5, LEVEL = 0x9E, PARTY = 0x1A };

extern u32 FIELD_ENCOUNT_RandPercent(void);
extern u32 FIELD_ENCOUNT_PickGroundSlot(u32 count);
extern u32 FIELD_ENCOUNT_PickWaterSlot(u32 count);
extern u32 FIELD_ENCOUNT_PickFishingSlot(u32 count);

enum { GROUND, WATER, FISHING };
static u32 roll;

/* wraps: ov021 FIELD_ENCOUNT_RandPercent */
u32 around_FIELD_ENCOUNT_RandPercent(void)
{
    return roll = FIELD_ENCOUNT_RandPercent();
}

static u32 Slot(u32 slot, u32 method, u32 count)
{
    struct Event_encounter_slot e = {{0}};

    e.method = method;
    e.roll = roll > 99 ? 99 : roll;
    e.slot = slot;
    e.slot_count = count;
    Fire(EVENT_encounter_slot, &e, sizeof e);
    return e.slot < count ? e.slot : slot;
}

/* wraps: ov021 FIELD_ENCOUNT_PickGroundSlot */
u32 around_FIELD_ENCOUNT_PickGroundSlot(u32 count)
{
    return Slot(FIELD_ENCOUNT_PickGroundSlot(count), GROUND, 12);
}

/* wraps: ov021 FIELD_ENCOUNT_PickWaterSlot */
u32 around_FIELD_ENCOUNT_PickWaterSlot(u32 count)
{
    return Slot(FIELD_ENCOUNT_PickWaterSlot(count), WATER, 5);
}

/* wraps: ov021 FIELD_ENCOUNT_PickFishingSlot */
u32 around_FIELD_ENCOUNT_PickFishingSlot(u32 count)
{
    return Slot(FIELD_ENCOUNT_PickFishingSlot(count), FISHING, 5);
}

/* The song a rule wants for the battle that starts: 0 for the game's own. */
u16 chosenSong;

extern struct GameEvent *EVENT_BATTLE_CreateScriptedBattle(struct GameSystem *system, struct FieldMap *map, struct BattleSetup *setup, int now, int effect);
extern void ENCEFF_SelectEffectAndBgm(int species, int effect, int wild, struct FieldMap *map, u32 *kind, u16 *song);
extern struct Party *BTL_SETUP_GetParty(struct BattleSetup *setup, int side);

enum { IT_WAITED = 0, SCRIPTED = 2 };

/* wraps: all ENCEFF_SelectEffectAndBgm */
void around_ENCEFF_SelectEffectAndBgm(int species, int effect, int wild, struct FieldMap *map, u32 *kind, u16 *song)
{
    ENCEFF_SelectEffectAndBgm(species, effect, wild, map, kind, song);
    if (chosenSong != 0) {
        *song = chosenSong;
        chosenSong = 0;
    }
}

/* wraps: all EVENT_BATTLE_CreateScriptedBattle */
struct GameEvent *around_EVENT_BATTLE_CreateScriptedBattle(struct GameSystem *system, struct FieldMap *map, struct BattleSetup *setup, int now, int effect)
{
    struct Party *party = BTL_SETUP_GetParty(setup, 1);
    struct PokemonParam *mon = party != 0 ? POKEPARTY_GetMember(party, 0) : 0;

    chosenSong = 0;
    if (now != 0 && mon != 0 && Wants(EVENT_encounter_static)) {
        struct Event_encounter_static e = {{0}};
        u32 species = POKE_TOOL_GetPartyValue(mon, SPECIES, 0), level = POKE_TOOL_GetPartyValue(mon, LEVEL, 0), kind;
        u16 song = 0;

        ENCEFF_SelectEffectAndBgm(species, effect, setup->rule == 1, map, &kind, &song);
        e.zone = StateRead(STATE_zone, 0, 0);
        e.species = species;
        e.level = level;
        e.kind = setup->trainer == 0 ? IT_WAITED : SCRIPTED;
        e.music = song;
        Fire(EVENT_encounter_static, &e, sizeof e);
        if (e.species != 0 && e.species != species) {
            POKE_TOOL_SetPartyValue(mon, SPECIES, e.species);
        }
        if (e.level != 0 && e.level != level) {
            POKE_TOOL_SetPartyValue(mon, LEVEL, e.level);
        }
        chosenSong = e.music == song ? 0 : e.music;
    }
    return EVENT_BATTLE_CreateScriptedBattle(system, map, setup, now, effect);
}

extern void FIELD_ENCOUNT_SetupTrainerBattle(struct FieldEncount *encount, struct BattleSetup *setup, u32 rule, u32 partner, u32 trainer, u32 second, u32 heap);
extern void new_SelectTrainerSong(int trainer, struct FieldMap *map, int *effect, u16 *song);

/* wraps: all FIELD_ENCOUNT_SetupTrainerBattle */
void around_FIELD_ENCOUNT_SetupTrainerBattle(struct FieldEncount *encount, struct BattleSetup *setup, u32 rule, u32 partner, u32 trainer, u32 second, u32 heap)
{
    enum { MULTI = 4 };

    chosenSong = 0;
    if (Wants(EVENT_encounter_trainer)) {
        struct Event_encounter_trainer e = {{0}};
        int effect;
        u16 song = 0;

        new_SelectTrainerSong(trainer, encount->map, &effect, &song);
        e.trainer_id = trainer;
        e.partner_id = partner != 0 ? partner : second;
        e.format = rule == 1 && partner != 0 ? MULTI : rule > 3 ? 0 : rule;
        e.music = song;
        Fire(EVENT_encounter_trainer, &e, sizeof e);
        chosenSong = e.music == song ? 0 : e.music;
    }
    FIELD_ENCOUNT_SetupTrainerBattle(encount, setup, rule, partner, trainer, second, heap);
}

struct Seen {
    void *trainer;
    int distance;
    u32 dir, object, id, kind;
};

extern struct GameEvent *EVENT_TRAINER_EYE_Check(struct FieldMap *map);
extern int EVENT_TRAINER_EYE_FindTrainer(struct FieldMap *map, void *but, struct Seen *out);

/* wraps: ov021 EVENT_TRAINER_EYE_Check */
struct GameEvent *around_EVENT_TRAINER_EYE_Check(struct FieldMap *map)
{
    struct Seen first, second;

    if (Wants(EVENT_trainer_spotted) && EVENT_TRAINER_EYE_FindTrainer(map, 0, &first) == 1) {
        struct Event_trainer_spotted e = {{0}};

        e.trainer_id = first.id;
        e.distance = first.distance;
        if (EVENT_TRAINER_EYE_FindTrainer(map, first.trainer, &second) == 1) {
            e.partner_id = second.id;
        }
        if (Fire(EVENT_trainer_spotted, &e, sizeof e)) {
            return 0;
        }
    }
    return EVENT_TRAINER_EYE_Check(map);
}

extern struct Mmdl *FIELD_EVENT_CHECK_SearchGridFrontMmdl(void *input, struct FieldMap *map);
extern struct Mmdl *FIELD_EVENT_CHECK_SearchRailFrontMmdl(void *input, struct FieldMap *map);

static int Talks(void)
{
    struct Event_npc_talk e = {{0}};

    e.zone = StateRead(STATE_zone, 0, 0);
    return !Fire(EVENT_npc_talk, &e, sizeof e);
}

/* wraps: ov021 FIELD_EVENT_CHECK_SearchGridFrontMmdl */
struct Mmdl *around_FIELD_EVENT_CHECK_SearchGridFrontMmdl(void *input, struct FieldMap *map)
{
    struct Mmdl *person = FIELD_EVENT_CHECK_SearchGridFrontMmdl(input, map);

    return person != 0 && Talks() ? person : 0;
}

/* wraps: ov021 FIELD_EVENT_CHECK_SearchRailFrontMmdl */
struct Mmdl *around_FIELD_EVENT_CHECK_SearchRailFrontMmdl(void *input, struct FieldMap *map)
{
    struct Mmdl *person = FIELD_EVENT_CHECK_SearchRailFrontMmdl(input, map);

    return person != 0 && Talks() ? person : 0;
}

extern int FIELD_SKILL_CHECK_CallHandler(int skill, struct GameSystem *system, void *map);

/* wraps: all FIELD_SKILL_CHECK_CallHandler */
int around_FIELD_SKILL_CHECK_CallHandler(int skill, struct GameSystem *system, void *map)
{
    struct Event_field_move e = {{0}};

    e.move = skill;
    return Fire(EVENT_field_move, &e, sizeof e) ? 0 : FIELD_SKILL_CHECK_CallHandler(skill, system, map);
}

extern struct GameEvent *EVENT_FIELD_MENU_Create(struct GameSystem *system, struct FieldMap *map, u32 id);
extern struct GameEvent *EVENT_FIELD_MENU_CreateForZone(struct GameSystem *system, struct FieldMap *map, u32 id);

static int Opens(void)
{
    struct Event_menu_open e = {{0}};

    return !Fire(EVENT_menu_open, &e, sizeof e);
}

/* wraps: ov021 EVENT_FIELD_MENU_Create */
struct GameEvent *around_EVENT_FIELD_MENU_Create(struct GameSystem *system, struct FieldMap *map, u32 id)
{
    return Opens() ? EVENT_FIELD_MENU_Create(system, map, id) : 0;
}

/* wraps: ov021 EVENT_FIELD_MENU_CreateForZone */
struct GameEvent *around_EVENT_FIELD_MENU_CreateForZone(struct GameSystem *system, struct FieldMap *map, u32 id)
{
    return Opens() ? EVENT_FIELD_MENU_CreateForZone(system, map, id) : 0;
}

extern int SCRCMD_PROC_FLD_CallOv170Event(struct ScriptVm *vm, struct ScrcmdWork *work);

/* A script opens the PC. Refused, the command still reads what follows it. */
/* wraps: all SCRCMD_PROC_FLD_CallOv170Event */
int around_SCRCMD_PROC_FLD_CallOv170Event(struct ScriptVm *vm, struct ScrcmdWork *work)
{
    struct Event_pc_open e = {{0}};

    if (Fire(EVENT_pc_open, &e, sizeof e)) {
        *SCRIPT_WORK_ReadWorkPointer(vm, work) = 0;
        SCRIPT_WORK_ReadWorkValue(vm, work);
        return 1;
    }
    return SCRCMD_PROC_FLD_CallOv170Event(vm, work);
}

extern struct GameEvent *EVENT_GAMECLEAR_Create(struct GameSystem *system, int mode);

/* wraps: all EVENT_GAMECLEAR_Create */
struct GameEvent *around_EVENT_GAMECLEAR_Create(struct GameSystem *system, int mode)
{
    if (Wants(EVENT_game_cleared)) {
        struct Event_game_cleared e = {{0}};
        u32 i;

        e.play_seconds = StateRead(STATE_play_seconds, 0, 0);
        e.team_count = POKEPARTY_GetCount(SaveBlock(PARTY));
        for (i = 0; i < e.team_count && i < 6; i++) {
            e.team[i].place = MON_PARTY;
            e.team[i].slot = i;
        }
        Fire(EVENT_game_cleared, &e, sizeof e);
    }
    return EVENT_GAMECLEAR_Create(system, mode);
}
