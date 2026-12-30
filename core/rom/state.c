/*
 * part: rules
 * What a mod's rules read and write in the game, as eidos answers them
 * (sdk/mod_rule/state.c). tools/rom-code.py lists the cases for the exporter.
 */
#include "rules.h"

#define PARTY_BLOCK 0x1A
#define BAG_BLOCK 0x19
#define HEAP 3

struct PokemonParam;
struct Party;
struct BoxPokemon;
struct BtlPokeParam;
struct FieldMap;
struct FieldPlayer;
struct GameData;
struct GameSystem;
struct PlayTime;
struct PlayerWork;

extern u32 POKEPARTY_GetCount(const struct Party *party);
extern struct PokemonParam *POKEPARTY_GetMember(struct Party *party, u32 slot);
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 arg);
extern void POKE_TOOL_SetBoxValue(struct BoxPokemon *mon, u32 field, u32 value);
extern void POKE_TOOL_SetPartyValue(struct PokemonParam *mon, u32 field, u32 value);
extern u32 POKE_TOOL_IsShiny(struct PokemonParam *mon);
extern void *MISC_GetBlock(void *save);
extern u32 MISC_CountBadges(void *misc);
extern u32 MISC_GetBadge(void *misc, u32 badge);
extern u32 MISC_GetMoney(void *misc);
extern void MISC_AddMoney(void *misc, u32 money);
extern void MISC_SubMoney(void *misc, u32 money);
extern void *ZUKAN_SAVE_GetBlock(void *save);
extern u32 ZUKAN_SAVE_IsCaught(void *dex, u16 species);
extern u32 MYITEM_SAVEDATA_GetItemQuantity(void *bag, u16 item, u16 heap);
extern void *sMsgSpeedSaveControl;
extern struct GameSystem *_GameSystemGlobal;
extern struct GameData *GAMESYSTEM_GetGameData(const struct GameSystem *system);
extern struct FieldMap *GAMESYSTEM_GetFieldMap(const struct GameSystem *system);
extern struct PlayerWork *GAME_DATA_GetMyPlayerWork(struct GameData *game);
extern u16 GAME_DATA_GetPlayerZoneId(const struct PlayerWork *player);
extern struct PlayTime *GAME_DATA_GetPlayTime(struct GameData *game);
extern u16 PLAYTIME_GetHours(const struct PlayTime *time);
extern u8 PLAYTIME_GetMinutes(const struct PlayTime *time);
extern u8 PLAYTIME_GetSeconds(const struct PlayTime *time);
extern u32 ZONEDATA_GetPlaceNameId(u32 zone);
extern struct FieldPlayer *FIELDMAP_GetFieldPlayer(struct FieldMap *map);
extern void FIELD_PLAYER_GetPos(struct FieldPlayer *player, s32 *position);
extern struct BoxPokemon *BOX_SAVEDATA_GetPokemon(struct GameData *game, u32 box, u32 slot);
extern u32 POKE_TOOL_GetBoxValue(struct BoxPokemon *mon, u32 field, u32 arg);
extern u32 POKE_TOOL_IsShinyOtIdPersonality(u32 trainer, u32 personality);
extern struct BtlPokeParam *BTL_SIDE_GetClientPokeParam(void *side, u32 client, u32 slot);
extern struct PokemonParam *BTL_POKEPARAM_GetMon(struct BtlPokeParam *poke);
extern int BTL_POKEPARAM_GetValue(struct BtlPokeParam *poke, int what);
extern u16 BTL_POKEPARAM_GetSpecies(struct BtlPokeParam *poke);
extern u16 BTL_POKEPARAM_GetItem(struct BtlPokeParam *poke);
extern void BTL_POKEPARAM_GetTypes(struct BtlPokeParam *poke, u8 *first, u8 *second);
extern u8 BTL_POKEPARAM_GetMoveCount(struct BtlPokeParam *poke);
extern u16 BTL_POKEPARAM_GetMoveId(struct BtlPokeParam *poke, int slot);
extern void BTL_POKEPARAM_AddHp(struct BtlPokeParam *poke, u16 amount);
extern void BTL_POKEPARAM_SubHp(struct BtlPokeParam *poke, u16 amount);

extern u32 POKE_TOOL_GetPersonalParam(u16 species, u16 form, u32 field);
extern u32 WAZA_TOOL_GetParam(u32 move, u32 what);
extern u32 FILE_UTIL_GetItemParam(u32 item, u32 what, u32 heap);
extern struct EventWork *GAME_DATA_GetEventWork(struct GameData *game);
extern u16 *ZONEDATA_GetEventWorkAddress(struct EventWork *work, u32 id);
extern u32 ZUKAN_SAVE_IsNationalDexEnabled(void *dex);
extern void ZUKAN_SAVE_EnableNationalDex(void *dex);
extern struct Config *SYSTEM_DATA_GetConfig(void *save);
extern u32 CONFIG_GetBattleStyle(const struct Config *config);

enum { LEVEL = 0x9E, HP = 0xA0, EGG = 0x4C, TYPE_1 = 0xAE, TYPE_2 = 0xAF };

/* The game's numbers of a Pokemon's values. */
static const struct {
    u8 state, field;
} fields[] = {
    {STATE_species, 0x05}, {STATE_level, LEVEL}, {STATE_hp, HP}, {STATE_max_hp, 0xA1}, {STATE_type1, TYPE_1},
    {STATE_type2, TYPE_2}, {STATE_held_item, 0x06}, {STATE_personality, 0x00}, {STATE_ot_id, 0x07},
    {STATE_exp, 0x08}, {STATE_friendship, 0x09}, {STATE_ability, 0x0A}, {STATE_move1, 0x36}, {STATE_move2, 0x37},
    {STATE_move3, 0x38}, {STATE_move4, 0x39}, {STATE_is_egg, EGG}, {STATE_gender, 0x6E}, {STATE_form, 0x6F},
    {STATE_nature, 0x70}, {STATE_has_nickname, 0x75}, {STATE_fateful, 0x6D}, {STATE_origin_game, 0x77},
    {STATE_met_location, 0x96}, {STATE_ball, 0x98}, {STATE_met_level, 0x99},
};

/* The game's numbers of what a species, a move or an item has. */
enum { OF_SPECIES, OF_MOVE, OF_ITEM };
static const struct {
    u8 state, of, field;
} data[] = {
    {STATE_species_type1, OF_SPECIES, 6}, {STATE_species_type2, OF_SPECIES, 7}, {STATE_catch_rate, OF_SPECIES, 8},
    {STATE_gender_ratio, OF_SPECIES, 20}, {STATE_growth, OF_SPECIES, 23}, {STATE_egg_group1, OF_SPECIES, 24},
    {STATE_egg_group2, OF_SPECIES, 25}, {STATE_species_stage, OF_SPECIES, 36}, {STATE_move_type, OF_MOVE, 0},
    {STATE_move_class, OF_MOVE, 2}, {STATE_move_power, OF_MOVE, 3}, {STATE_item_pocket, OF_ITEM, 5},
};

/* The variables a script can use. */
#define WORK(id) ((u32)(id) >= 0x4000 && (u32)(id) < 0x8000)

struct GameData *GameNow(void)
{
    return GAMESYSTEM_GetGameData(_GameSystemGlobal);
}

/* The battle has two copies of each: its own (1), and what the player sees. */
static struct BtlPokeParam *Fighter(s32 sub, u32 copy)
{
    u32 client = (u32)sub >> 16 & 0xFF, slot = (u32)sub >> 24;

    if (battle.main == 0 || (sub & 0xFF) != MON_BATTLE || client > 3 || slot > 5) {
        return 0;
    }
    return BTL_SIDE_GetClientPokeParam((u8 *)battle.main + 0xC8 + 0xE8 * copy, client, slot);
}

static struct PokemonParam *Member(s32 slot)
{
    struct Party *party = SaveBlock(PARTY_BLOCK);

    return party != 0 && (u32)slot < POKEPARTY_GetCount(party) ? POKEPARTY_GetMember(party, slot) : 0;
}

/* A Pokemon of the party, or what a battle's one began as. */
static struct PokemonParam *Named(s32 sub, int mon)
{
    if (mon) {
        struct BtlPokeParam *poke = Fighter(sub, 1);

        if (poke != 0) {
            return BTL_POKEPARAM_GetMon(poke);
        }
        return (sub & 0xFF) == MON_PARTY ? Member((u32)sub >> 24) : 0;
    }
    return Member(sub < 0 ? 0 : sub);
}

/* Over the party without its eggs. */
static s32 WholeParty(u32 state, u32 type)
{
    struct PokemonParam *mon;
    s32 best = 0;
    u32 i;

    for (i = 0; (mon = Member(i)) != 0; i++) {
        u32 level = POKE_TOOL_GetPartyValue(mon, LEVEL, 0);

        if (POKE_TOOL_GetPartyValue(mon, EGG, 0)) {
            continue;
        }
        if (state == STATE_party_max_level) {
            best = (s32)level > best ? (s32)level : best;
        } else if (state == STATE_party_alive) {
            best += POKE_TOOL_GetPartyValue(mon, HP, 0) != 0;
        } else {
            best |= POKE_TOOL_GetPartyValue(mon, TYPE_1, 0) == type || POKE_TOOL_GetPartyValue(mon, TYPE_2, 0) == type;
        }
    }
    return best;
}

/* In the party or a box, and not as an egg. */
static int Owned(u32 species)
{
    enum { SPECIES = 5, BOXES = 24, SLOTS = 30 };
    struct GameData *game = GameNow();
    struct PokemonParam *mon;
    u32 i;

    for (i = 0; (mon = Member(i)) != 0; i++) {
        if (POKE_TOOL_GetPartyValue(mon, SPECIES, 0) == species && !POKE_TOOL_GetPartyValue(mon, EGG, 0)) {
            return 1;
        }
    }
    for (i = 0; i < BOXES * SLOTS; i++) {
        struct BoxPokemon *boxed = BOX_SAVEDATA_GetPokemon(game, i / SLOTS, i % SLOTS);

        if (POKE_TOOL_GetBoxValue(boxed, SPECIES, 0) == species && !POKE_TOOL_GetBoxValue(boxed, EGG, 0)) {
            return 1;
        }
    }
    return 0;
}

u32 StatePersonality(s32 sub, int isMon)
{
    struct PokemonParam *mon = 0;

    if (!isMon || (sub & 0xFF) != MON_BATTLE || (sub >> 8 & 0xFF) == 0) {
        mon = Named(sub, isMon);
    }
    return mon != 0 ? POKE_TOOL_GetPartyValue(mon, 0, 0) : 0;
}

/* 1 with the value when a battle changes it. */
static int InBattle(struct BtlPokeParam *poke, u32 state, s32 *out)
{
    u8 types[2];

    switch (state) {
    case STATE_species:
        *out = BTL_POKEPARAM_GetSpecies(poke);
        return 1;
    case STATE_held_item:
        *out = BTL_POKEPARAM_GetItem(poke);
        return 1;
    case STATE_type1:
    case STATE_type2:
        BTL_POKEPARAM_GetTypes(poke, &types[0], &types[1]);
        *out = types[state == STATE_type2];
        return 1;
    case STATE_hp:
        *out = BTL_POKEPARAM_GetValue(poke, 13);
        return 1;
    case STATE_max_hp:
        *out = BTL_POKEPARAM_GetValue(poke, 14);
        return 1;
    case STATE_level:
        *out = BTL_POKEPARAM_GetValue(poke, 15);
        return 1;
    case STATE_gender:
        *out = BTL_POKEPARAM_GetValue(poke, 18);
        return 1;
    case STATE_form:
        *out = BTL_POKEPARAM_GetValue(poke, 19);
        return 1;
    case STATE_exp:
        *out = BTL_POKEPARAM_GetValue(poke, 20);
        return 1;
    case STATE_move1:
    case STATE_move2:
    case STATE_move3:
    case STATE_move4:
        *out = state - STATE_move1 < BTL_POKEPARAM_GetMoveCount(poke) ? BTL_POKEPARAM_GetMoveId(poke, state - STATE_move1) : 0;
        return 1;
    }
    return 0;
}

/* The battle gimmicks' numbers of a Pokemon share one that the game never
 * reads: where each starts and its bits. A Tera type is one higher there. */
static const struct {
    u8 state, first, bits, most;
} gimmicks[] = {
    {STATE_tera_type, 8, 31, 31}, {STATE_dynamax_level, 13, 15, 10}, {STATE_gigantamax, 17, 1, 1},
};

static int Gimmick(u32 state)
{
    u32 i;

    for (i = 0; i < sizeof gimmicks / sizeof gimmicks[0]; i++) {
        if (gimmicks[i].state == state) {
            return i;
        }
    }
    return -1;
}

static s32 ReadGimmick(int i, u32 all)
{
    return (all >> gimmicks[i].first & gimmicks[i].bits) - (gimmicks[i].state == STATE_tera_type);
}

static int WriteGimmick(int i, u32 *all, s32 value)
{
    value += gimmicks[i].state == STATE_tera_type;
    if (value < 0 || value > gimmicks[i].most) {
        return 0;
    }
    *all = (*all & ~((u32)gimmicks[i].bits << gimmicks[i].first)) | (u32)value << gimmicks[i].first;
    return 1;
}

static s32 Boxed(u32 state, s32 sub)
{
    struct BoxPokemon *mon = BOX_SAVEDATA_GetPokemon(GameNow(), (u32)sub >> 16 & 0xFF, (u32)sub >> 24);
    u32 i;

    if (Gimmick(state) >= 0) {
        return ReadGimmick(Gimmick(state), POKE_TOOL_GetBoxValue(mon, GIMMICKS, 0));
    }
    if (state == STATE_shiny) {
        return POKE_TOOL_IsShinyOtIdPersonality(POKE_TOOL_GetBoxValue(mon, 7, 0), POKE_TOOL_GetBoxValue(mon, 0, 0)) != 0;
    }
    for (i = 0; i < sizeof fields / sizeof fields[0]; i++) {
        if (fields[i].state == state) {
            return POKE_TOOL_GetBoxValue(mon, fields[i].field, 0);
        }
    }
    return 0;
}

static s32 PlayerAt(int z)
{
    struct FieldMap *map = GAMESYSTEM_GetFieldMap(_GameSystemGlobal);
    s32 at[3];

    if (map == 0) {
        return 0;
    }
    FIELD_PLAYER_GetPos(FIELDMAP_GetFieldPlayer(map), at);
    return CELL(at[z ? 2 : 0]);
}

s32 StateRead(u32 state, s32 sub, int isMon)
{
    struct BtlPokeParam *poke;
    struct PlayTime *time;
    s32 value;
    void *save = sMsgSpeedSaveControl;
    struct PokemonParam *mon;
    u32 i;

    if (save == 0) {
        return 0;
    }
    switch (state) {
    case STATE_money:
        return MISC_GetMoney(MISC_GetBlock(save));
    case STATE_badges:
        return MISC_CountBadges(MISC_GetBlock(save));
    case STATE_badge:
        return (u32)sub < 8 && MISC_GetBadge(MISC_GetBlock(save), sub) != 0;
    case STATE_party_count:
        return POKEPARTY_GetCount(SaveBlock(PARTY_BLOCK));
    case STATE_party_max_level:
    case STATE_party_alive:
    case STATE_party_has_type:
        return WholeParty(state, sub);
    case STATE_caught:
        return ZUKAN_SAVE_IsCaught(ZUKAN_SAVE_GetBlock(save), sub) != 0;
    case STATE_owned:
        return Owned(sub);
    case STATE_species_bst:
        for (value = 0, i = 0; i < 6; i++) {
            value += POKE_TOOL_GetPersonalParam(sub, 0, i);
        }
        return value;
    case STATE_national_dex:
        return ZUKAN_SAVE_IsNationalDexEnabled(ZUKAN_SAVE_GetBlock(save)) != 0;
    case STATE_battle_style:
        return CONFIG_GetBattleStyle(SYSTEM_DATA_GetConfig(save));
    case STATE_work:
        return WORK(sub) ? *ZONEDATA_GetEventWorkAddress(GAME_DATA_GetEventWork(GameNow()), sub) : 0;
    case STATE_zone:
        return GAME_DATA_GetPlayerZoneId(GAME_DATA_GetMyPlayerWork(GameNow()));
    case STATE_area:
        return ZONEDATA_GetPlaceNameId(GAME_DATA_GetPlayerZoneId(GAME_DATA_GetMyPlayerWork(GameNow())));
    case STATE_area_of:
        return ZONEDATA_GetPlaceNameId(sub);
    case STATE_player_x:
        return PlayerAt(0);
    case STATE_player_z:
        return PlayerAt(1);
    case STATE_play_seconds:
        time = GAME_DATA_GetPlayTime(GameNow());
        return PLAYTIME_GetHours(time) * 3600 + PLAYTIME_GetMinutes(time) * 60 + PLAYTIME_GetSeconds(time);
    case STATE_battle_value:
    case STATE_battle_ratio:
    case STATE_battle_work:
    case STATE_battle_grounded:
    case STATE_battle_terrain:
    case STATE_battle_terrain_turns:
    case STATE_battle_weather:
    case STATE_battle_weather_turns:
        return battle.code != 0 ? battle.code->read(state, sub) : 0;
    case STATE_in_battle:
        return battle.on;
    case STATE_wild_battle:
        return battle.wild;
    case STATE_battle_trainer:
        return battle.trainers[0];
    case STATE_battle_trainer2:
        return battle.trainers[1];
    case STATE_place:
        return isMon ? sub & 0xFF : MON_PARTY;
    case STATE_side:
        return isMon ? sub >> 8 & 0xFF : 0;
    case STATE_item_count:
        return sub > 0 && sub <= 0xFFFF ? MYITEM_SAVEDATA_GetItemQuantity(SaveBlock(BAG_BLOCK), sub, HEAP) : 0;
    }
    for (i = 0; i < sizeof data / sizeof data[0]; i++) {
        if (data[i].state == state) {
            u32 field = data[i].field;

            return data[i].of == OF_SPECIES ? POKE_TOOL_GetPersonalParam(sub, 0, field) : data[i].of == OF_MOVE ? WAZA_TOOL_GetParam(sub, field) : FILE_UTIL_GetItemParam(sub, field, HEAP);
        }
    }
    if (isMon && (sub & 0xFF) == MON_BOX) {
        return Boxed(state, sub);
    }
    poke = isMon ? Fighter(sub, 1) : 0;
    if (poke != 0 && InBattle(poke, state, &value)) {
        return value;
    }
    mon = Named(sub, isMon);
    if (mon == 0) {
        return 0;
    }
    if (state == STATE_shiny) {
        return POKE_TOOL_IsShiny(mon) == 1;
    }
    if (Gimmick(state) >= 0) {
        return ReadGimmick(Gimmick(state), POKE_TOOL_GetPartyValue(mon, GIMMICKS, 0));
    }
    for (i = 0; i < sizeof fields / sizeof fields[0]; i++) {
        if (fields[i].state == state) {
            return POKE_TOOL_GetPartyValue(mon, fields[i].field, 0);
        }
    }
    return 0;
}

/* writes: money hp work national_dex tera_type dynamax_level gigantamax battle_value battle_ratio battle_work */
int StateWrite(u32 state, s32 sub, int isMon, s32 value)
{
    struct PokemonParam *mon;

    if (sMsgSpeedSaveControl == 0) {
        return 0;
    }
    if (state == STATE_money) {
        void *misc = MISC_GetBlock(sMsgSpeedSaveControl);
        u32 now = MISC_GetMoney(misc);

        if ((u32)value > now) {
            MISC_AddMoney(misc, value - now);
        } else {
            MISC_SubMoney(misc, now - value);
        }
        return MISC_GetMoney(misc) == (u32)value; /* the game keeps it in 0 to 9999999 */
    }
    if (state == STATE_work && WORK(sub)) {
        *ZONEDATA_GetEventWorkAddress(GAME_DATA_GetEventWork(GameNow()), sub) = value;
        return 1;
    }
    if (state == STATE_national_dex && value == 1) { /* the game cannot turn it off */
        ZUKAN_SAVE_EnableNationalDex(ZUKAN_SAVE_GetBlock(sMsgSpeedSaveControl));
        return 1;
    }
    if (state == STATE_battle_value || state == STATE_battle_ratio || state == STATE_battle_work) {
        return battle.code != 0 && battle.code->write(state, sub, value);
    }
    if (Gimmick(state) >= 0) {
        struct BoxPokemon *boxed = 0;
        u32 all;

        if (isMon && (sub & 0xFF) == MON_BATTLE) {
            return 0;
        }
        if (isMon && (sub & 0xFF) == MON_BOX) {
            boxed = BOX_SAVEDATA_GetPokemon(GameNow(), (u32)sub >> 16 & 0xFF, (u32)sub >> 24);
        }
        mon = boxed != 0 ? 0 : Named(sub, isMon);
        if (boxed == 0 && mon == 0) {
            return 0;
        }
        all = boxed != 0 ? POKE_TOOL_GetBoxValue(boxed, GIMMICKS, 0) : POKE_TOOL_GetPartyValue(mon, GIMMICKS, 0);
        if (!WriteGimmick(Gimmick(state), &all, value)) {
            return 0;
        }
        if (boxed != 0) {
            POKE_TOOL_SetBoxValue(boxed, GIMMICKS, all);
        } else {
            POKE_TOOL_SetPartyValue(mon, GIMMICKS, all);
        }
        return 1;
    }
    if (state != STATE_hp) {
        return 0;
    }
    if (isMon && Fighter(sub, 1) != 0) {
        u32 copy;

        for (copy = 0; copy < 2; copy++) {
            struct BtlPokeParam *poke = Fighter(sub, copy);
            s32 now = BTL_POKEPARAM_GetValue(poke, 13);

            if (value > now) {
                BTL_POKEPARAM_AddHp(poke, value - now);
            } else {
                BTL_POKEPARAM_SubHp(poke, now - (value < 0 ? 0 : value));
            }
        }
        return 1;
    }
    mon = Named(sub, isMon);
    if (mon == 0) {
        return 0;
    }
    POKE_TOOL_SetPartyValue(mon, HP, value);
    return 1;
}
