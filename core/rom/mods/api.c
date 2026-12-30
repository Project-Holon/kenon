/*
 * The calls of eidos_wasm.h in an exported ROM. tools/rom-code.py compiles
 * this once, and the export links it with the mod's own code (rommods.rs):
 * what the mod does not call is left out.
 *
 * What a call does to the game is eidos's own file (sdk/mod_state.c): it
 * works through the game's functions, and the ROM has them too.
 */
#define ov093_BTL_SIDE_GetClientPokeParam BTL_SIDE_GetClientPokeParam
#define ov093_BTL_POKEPARAM_GetMajorStatusIndex BTL_POKEPARAM_GetMajorStatusIndex
#define ov093_BTL_POKEPARAM_GetMoveId BTL_POKEPARAM_GetMoveId
#define ov093_BTL_POKEPARAM_GetMovePPChecked BTL_POKEPARAM_GetMovePPChecked
#define ov093_BTL_POKEPARAM_GetMoveCount BTL_POKEPARAM_GetMoveCount
#define ov093_BTL_CALC_GetTypeAffinity BTL_CALC_GetTypeAffinity
#define ov093_BTL_CALC_CombineTypeAffinity BTL_CALC_CombineTypeAffinity
#define ov010_SCRCMD_NETWORK_CreateWhiteOutEvent SCRCMD_NETWORK_CreateWhiteOutEvent
#define ov021_FIELDMAP_GetFieldPlayer FIELDMAP_GetFieldPlayer
/* its own header has other ones of these */
#define eidos_mod_start native_mod_start
#define eidos_mod_stop native_mod_stop
#include "mod_state.c"
#undef eidos_mod_start
#undef eidos_mod_stop
#include "eidos_wasm.h"
#include "mods.h"

#define HANDLERS 128
#define COMMANDS 64
#define MACHINES_WAITING 4
#define MOD_HEAP 0xAC /* the last number, which the game uses for none */
#define TEXTS 8
#define UNITS 160
#define NAME_STATE 0x65746174u /* of the mod's own data in the store */
#define SIZE_KEY -1

/* What the exporter writes beside the mod's code. */
extern const char kenon_mod_name[];
struct ModName {
    const char *name;
    u32 value;
};
extern const struct ModName kenon_mod_settings[]; /* the name in the store */
extern const struct ModName kenon_mod_tables[]; /* the row of kenon.ruleTables */

extern void *_GameSystemGlobal;
void *bw_dsref__GameSystemGlobal = &_GameSystemGlobal;
void *malloc(size_t size);
u32 bw_debug_whiteouts;
extern const int g_pm_language;
extern void *GFL_HEAP_Alloc(u32 heap, u32 size, int clear, const char *file, u32 line);
extern u64 OS_GetTick(void);
extern int BTL_SERVER_FLOW_GetEffectiveWeather(void *flow);
extern u16 *ZONEDATA_GetEventWorkAddress(struct EventWork *work, u32 id);
extern void ZUKAN_SAVE_EnableNationalDex(void *dex);
extern u32 ZUKAN_SAVE_IsNationalDexEnabled(void *dex);

/* A mod's memory is a heap of the game's kind, in what the main arena has left
 * below our block: 8 KB or more. An allocator the mod brings, which has a
 * block of up to 1 MB, gives way to this one (rommods.rs). In front of
 * each block are where the game's begins and the size asked for. */
extern u32 GFL_HEAP_GetAllocatableSize(u32 heap);
extern void GFL_HEAP_RegisterBlockHeap(void *block, u32 size, u32 heap);
extern u32 OS_GetArenaLo(int arena);
extern u32 OS_GetArenaHi(int arena);
extern void *OS_AllocFromArenaLo(int arena, u32 size, u32 align);

static void MakeHeap(void)
{
    u32 size = (OS_GetArenaHi(0) - (OS_GetArenaLo(0) + 31 & ~31)) & ~31;

    GFL_HEAP_RegisterBlockHeap(OS_AllocFromArenaLo(0, size, 32), size, MOD_HEAP);
}

void *malloc(size_t size)
{
    u32 *from, *block;

    if (size > 0x400000 || size + 64 > GFL_HEAP_GetAllocatableSize(MOD_HEAP)) {
        return 0;
    }
    from = GFL_HEAP_Alloc(MOD_HEAP, size + 16, 0, "mod", 0);
    block = (u32 *)(((u32)from + 15) & ~7u);
    block[-2] = (u32)from;
    block[-1] = size;
    return block;
}

void free(void *block)
{
    if (block != 0) {
        GFL_HEAP_Free((void *)((u32 *)block)[-2]);
    }
}

void *calloc(size_t count, size_t size)
{
    void *block = size != 0 && count > 0x400000 / size ? 0 : malloc(count * size);

    return block != 0 ? memset(block, 0, count * size) : 0;
}

void *realloc(void *block, size_t size)
{
    void *next = block != 0 && size == 0 ? 0 : malloc(size);
    u32 old = block != 0 ? ((u32 *)block)[-1] : 0;

    if (next != 0) {
        memcpy(next, block, old < size ? old : size);
    }
    if (next != 0 || size == 0) {
        free(block);
    }
    return next;
}

void *mod_alloc(size_t size)
{
    return malloc(size);
}

void mod_free(void *block)
{
    free(block);
}

/* The TMs a project adds are in kenon.machines, from bit 101 on. */
u32 bw_machine_item_of_bit(u32 bit)
{
    return bit >= MACHINES && bit - MACHINES < kenon.machineCount ? kenon.machines[bit - MACHINES].item : 0;
}

/* As battlecode.c has it, which is only there in a battle. */
u32 bw_limit_get(int id)
{
    return id == BW_PORT_LIMIT_ITEM_LAST ? kenon.lastItem : id == BW_PORT_LIMIT_MOVE_LAST ? kenon.lastMove : kenon.lastSpecies;
}

int bw_overlay_is_loaded(u32 id)
{
    return battle.on && battle.main != 0; /* 93, the only one asked about */
}

void bw_mod_export_set_game_data(void *game)
{
}

/* ---- The way in (mods.c) ---- */

static struct {
    u32 kind;
    EidosHandler run;
} handlers[HANDLERS];
static u32 handlerCount;
static void (*everyFrame)(void);
static u8 started;
static struct {
    u32 key;
    EidosScriptCmdHandler run;
    s32 count;
} commands[COMMANDS];
static u32 commandCount;
static void *commandWork; /* the game's, of the script that runs a command */
extern void *SCRCMD_WORK_GetScriptWork(void *commandWork);
extern u16 *SCRIPT_WORK_GetWorkPtr(void *work, void *data, u32 id);
static struct {
    void *vm;
    const u8 *at; /* the command that waits */
    u32 id;
    u16 call;
} machines[MACHINES_WAITING];
static u32 machineIds;

static void Bind(void)
{
    g_battle_main = battle.on ? battle.main : 0;
    g_battle_wild = battle.on ? battle.wild : -1;
    g_battle_trainers[0] = battle.trainers[0];
    g_battle_trainers[1] = battle.trainers[1];
    g_battle_static = battle.fixed;
    bw_mod_state_frame();
}

/* The end of the game's code in the fast memory. The game never asks for the
 * rest of it, and the mod's biggest empty tables start there (rommods.rs). */
extern u8 kenon_mod_fast[];

static void Start(void)
{
    if (!started) {
        started = 1;
        MakeHeap();
        memset(kenon_mod_fast, 0, 0x02000000 - (u32)kenon_mod_fast);
        Bind();
        if (eidos_mod_start() != 0) {
            handlerCount = commandCount = 0;
            everyFrame = 0;
        }
    }
}

static int Event(u32 kind, void *event)
{
    u32 i;
    int refused = 0, bound = 0;

    Start();
    for (i = 0; i < handlerCount; i++) {
        if (handlers[i].kind == kind) {
            if (!bound) {
                bound = 1;
                Bind();
            }
            refused |= handlers[i].run(event) == EIDOS_EVENT_REFUSE;
        }
    }
    return refused;
}

static int Wanted(u32 kind)
{
    u32 i;

    Start();
    for (i = 0; i < handlerCount && handlers[i].kind != kind; i++) {
    }
    return i < handlerCount;
}

static void Frame(void)
{
    Start();
    Bind();
    if (g_move_count != 0 && bw_mod_state_quiet_field() != 0) {
        bw_mod_state_apply_pending();
    }
    if (everyFrame != 0) {
        everyFrame();
    }
}

static u32 Half(const u8 *at)
{
    return at[0] | at[1] << 8;
}

static u32 Machine(void *vm)
{
    u32 i, spare = machineIds % MACHINES_WAITING;

    for (i = 0; i < MACHINES_WAITING; i++) {
        if (machines[i].vm == vm) {
            return i;
        }
    }
    machines[spare].vm = vm;
    machines[spare].at = 0;
    machines[spare].id = ++machineIds;
    return spare;
}

/* A saved variable, or one of the script's own: as many as the game has. */
static u16 *Work(u32 id)
{
    void *data = GameNow();

    if (data != 0 && id - 0x4000 < 0x13E) {
        return ZONEDATA_GetEventWorkAddress((struct EventWork *)GAME_DATA_GetEventWork(data), id);
    }
    return id - 0x8000 < 96 && commandWork != 0 ? SCRIPT_WORK_GetWorkPtr(SCRCMD_WORK_GetScriptWork(commandWork), data, id) : 0;
}

static u32 WorkValue(u32 id)
{
    const u16 *at = Work(id);

    return id < 0x4000 ? id : at != 0 ? *at : 0;
}

static int RunCommand(void *vm, const u8 **at, u32 command)
{
    const u8 *from = *at;
    EidosScriptCmd c;
    u32 key, size, i, m;
    s32 done;

    Start();
    if (command == MOD_HAS_COMMAND) { /* the key, and the variable that gets 1 or 0 */
        u16 *out = Work(Half(from + 4));

        key = Half(from) | Half(from + 2) << 16;
        for (i = 0; i < commandCount && commands[i].key != key; i++) {
        }
        if (out != 0) {
            *out = i < commandCount;
        }
        *at = from + 6;
        return 0;
    }
    size = Half(from);
    from += 2;
    *at = from + size;
    if (size < 4 || size & 1 || (size - 4) / 2 > 32) {
        return 0;
    }
    c.key = Half(from) | Half(from + 2) << 16;
    c.argc = (size - 4) / 2;
    for (i = 0; i < commandCount && commands[i].key != c.key; i++) {
    }
    if (i == commandCount || (commands[i].count >= 0 && commands[i].count != c.argc)) {
        return 0;
    }
    key = i;
    for (i = 0; i < 32; i++) {
        c.args[i] = c.values[i] = 0;
    }
    for (i = 0; i < c.argc; i++) {
        c.args[i] = Half(from + 4 + i * 2);
        c.values[i] = WorkValue(c.args[i]);
    }
    m = Machine(vm);
    c.vm = machines[m].id;
    c.call = machines[m].at == from ? machines[m].call + 1 : 0;
    Bind();
    done = commands[key].run(&c);
    if (done == EIDOS_SCRIPT_CMD_WAIT) {
        machines[m].at = from;
        machines[m].call = c.call;
        *at = from - 4; /* the command again */
        return 1;
    }
    machines[m].at = 0;
    return done == EIDOS_SCRIPT_CMD_YIELD;
}

static int Command(void *vm, const u8 **at, u32 command, void *user)
{
    int next;

    commandWork = user;
    next = RunCommand(vm, at, command);
    commandWork = 0;
    return next;
}

const struct Mods kenon_mods = {Event, Wanted, Frame, Command};

/* ---- The core ---- */

void eidos_log(const char *text, uint32_t len)
{
}

int32_t eidos_on(uint32_t kind, uint32_t handler_index)
{
    if (handlerCount == HANDLERS || handler_index == 0) {
        return -1;
    }
    handlers[handlerCount].kind = kind;
    handlers[handlerCount++].run = (EidosHandler)handler_index;
    return 0;
}

void eidos_on_frame(uint32_t fn_index)
{
    everyFrame = (void (*)(void))fn_index;
}

static u32 KeyOf(const char *name)
{
    const char *parts[] = {kenon_mod_name, ":", name};
    u32 hash = 2166136261u, i;

    for (i = 0; i < 3; i++) {
        const char *s = parts[i];

        while (*s != 0) {
            hash = (hash ^ (u8)*s++) * 16777619u;
        }
    }
    return hash;
}

int32_t eidos_script_command(const char *name, uint32_t fn_index, int32_t argc)
{
    u32 key = KeyOf(name), i;

    if (fn_index == 0 || argc < -1 || argc > 32) {
        return -1;
    }
    for (i = 0; i < commandCount && commands[i].key != key; i++) {
    }
    if (i == COMMANDS) {
        return -1;
    }
    commands[i].key = key;
    commands[i].run = (EidosScriptCmdHandler)fn_index;
    commands[i].count = argc;
    commandCount += i == commandCount;
    return 0;
}

#define MEMORY(at, size) ((at) >= 0x02000000u && (at) < 0x02400000u && (size) <= 0x02400000u - (at))

uint32_t eidos_rd8(uint32_t at) { return MEMORY(at, 1) ? *(volatile u8 *)at : 0; }
uint32_t eidos_rd16(uint32_t at) { return MEMORY(at, 2) ? *(volatile u16 *)(at & ~1u) : 0; }
uint32_t eidos_rd32(uint32_t at) { return MEMORY(at, 4) ? *(volatile u32 *)(at & ~3u) : 0; }

void eidos_wr8(uint32_t at, uint32_t value)
{
    if (MEMORY(at, 1)) {
        *(volatile u8 *)at = value;
    }
}

void eidos_wr16(uint32_t at, uint32_t value)
{
    if (MEMORY(at, 2)) {
        *(volatile u16 *)(at & ~1u) = value;
    }
}

void eidos_wr32(uint32_t at, uint32_t value)
{
    if (MEMORY(at, 4)) {
        *(volatile u32 *)(at & ~3u) = value;
    }
}

int32_t eidos_read(uint32_t at, void *dst, uint32_t len)
{
    if (!MEMORY(at, len)) {
        return -1;
    }
    memcpy(dst, (const void *)at, len);
    return 0;
}

int32_t eidos_write(uint32_t at, const void *src, uint32_t len)
{
    if (!MEMORY(at, len)) {
        return -1;
    }
    memcpy((void *)at, src, len);
    return 0;
}

/* ---- The game ---- */

#define REF uint32_t handle, uint32_t place, uint32_t side, uint32_t box, uint32_t slot
#define MADE ((BwMonRef){handle, place, side, box, slot})

uint32_t eidos_party_count(void) { return state_party_count(); }
int32_t eidos_party_ref(uint32_t slot, EidosMonRef *out) { return state_party_ref(slot, (BwMonRef *)out); }
int32_t eidos_party_get(REF, uint32_t field, uint32_t *out) { return state_party_get(MADE, field, (u32 *)out); }
int32_t eidos_party_set(REF, uint32_t field, uint32_t value) { return state_party_set(MADE, field, value); }
uint32_t eidos_box_count(void) { return state_box_count(); }
int32_t eidos_box_ref(uint32_t box, uint32_t slot, EidosMonRef *out) { return state_box_ref(box, slot, (BwMonRef *)out); }
int32_t eidos_box_get(REF, uint32_t field, uint32_t *out) { return state_box_get(MADE, field, (u32 *)out); }
int32_t eidos_box_set(REF, uint32_t field, uint32_t value) { return state_box_set(MADE, field, value); }
int32_t eidos_battle_ref(uint32_t side, uint32_t slot, EidosMonRef *out) { return state_battle_ref(side, slot, (BwMonRef *)out); }
int32_t eidos_battle_get(REF, uint32_t field, uint32_t *out) { return state_battle_get(MADE, field, (u32 *)out); }
int32_t eidos_battle_set(REF, uint32_t field, uint32_t value) { return state_battle_set(MADE, field, value); }
int32_t eidos_species_value(uint32_t species, uint32_t field, uint32_t *out) { return state_species_value(species, field, (u32 *)out); }
int32_t eidos_species_shiny(uint32_t personality, uint32_t species) { return state_species_shiny(personality, species); }
int32_t eidos_dex_caught(uint32_t species) { return state_dex_caught(species); }
uint32_t eidos_badge_count(void) { return state_badge_count(); }
int32_t eidos_badge_has(uint32_t badge) { return state_badge_has(badge); }
uint32_t eidos_money(void) { return state_money(); }
int32_t eidos_money_set(uint32_t amount) { return state_money_set(amount); }
int32_t eidos_flag(uint32_t flag, uint32_t *out) { return state_flag(flag, (u32 *)out); }
int32_t eidos_flag_set(uint32_t flag, uint32_t value) { return state_flag_set(flag, value); }
uint32_t eidos_zone(void) { return state_zone(); }
int32_t eidos_player_pos(int16_t *x, int16_t *y, int16_t *z) { return state_player_pos(x, y, z); }
uint32_t eidos_battle_style(void) { return state_battle_style(); }
int32_t eidos_mon_to_box(REF) { return state_mon_to_box(MADE); }
int32_t eidos_mon_take_item(REF) { return state_mon_take_item(MADE); }
int32_t eidos_mon_release(REF) { return state_mon_release(MADE); }
int32_t eidos_item_count(uint32_t item) { return state_item_count(item); }
int32_t eidos_item_add(uint32_t item, uint32_t count) { return state_item_add(item, count); }
int32_t eidos_area_of(uint32_t zone) { return state_area_of(zone); }
int32_t eidos_battle_wild(void) { return state_battle_wild(); }
uint32_t eidos_play_seconds(void) { return state_play_seconds(); }
int32_t eidos_item_value(uint32_t item, uint32_t field, uint32_t *out) { return state_item_value(item, field, (u32 *)out); }
int32_t eidos_move_value(uint32_t move, uint32_t field, uint32_t *out) { return state_move_value(move, field, (u32 *)out); }
int32_t eidos_mon_to_box_n(REF, uint32_t to) { return state_mon_to_box_n(MADE, to); }
int32_t eidos_mon_from_box(uint32_t box, uint32_t slot) { return state_mon_from_box(box, slot); }
int32_t eidos_mon_recalc(REF) { return state_mon_recalc(MADE); }
int32_t eidos_species_base(uint32_t species) { return state_species_base(species); }
int32_t eidos_battle_trainer(uint32_t n) { return state_battle_trainer(n); }
int32_t eidos_type_effect(uint32_t atk, uint32_t def1, uint32_t def2) { return state_type_effect(atk, def1, def2); }
int32_t eidos_battle_weather(void) { return battle.on && battle.flow != 0 ? BTL_SERVER_FLOW_GetEffectiveWeather(battle.flow) : -1; }
int32_t eidos_species_learns(uint32_t species, uint32_t form, uint32_t move, uint32_t level) { return state_species_learns(species, form, move, level); }
int32_t eidos_whiteout(void) { return state_whiteout(); }

int32_t eidos_work_get(uint32_t id, uint16_t *out)
{
    u16 *at = Work(id);

    if (at == 0 || out == 0) {
        return -1;
    }
    *out = *at;
    return 0;
}

int32_t eidos_work_set(uint32_t id, uint32_t value)
{
    u16 *at = Work(id);

    if (at == 0 || value > 0xFFFF) {
        return -1;
    }
    *at = value;
    return 0;
}

int32_t eidos_badge_set(uint32_t bit)
{
    if (bit > 7 || g_game_data == 0) {
        return -1;
    }
    MISC_SetBadge(live_misc_save(), bit);
    return 0;
}

int32_t eidos_game_code(char *out, uint32_t size)
{
    u32 i;

    if (out == 0 || size < 5) {
        return -1;
    }
    for (i = 0; i < 4; i++) {
        out[i] = ((const char *)0x02FFFE0C)[i]; /* the header, as the DS keeps it */
    }
    out[4] = 0;
    return 0;
}

int32_t eidos_national_dex(void) { return g_game_data != 0 ? ZUKAN_SAVE_IsNationalDexEnabled(ZUKAN_SAVE_GetFromGameData(g_game_data)) != 0 : -1; }

int32_t eidos_national_dex_set(void)
{
    if (g_game_data == 0) {
        return -1;
    }
    ZUKAN_SAVE_EnableNationalDex(ZUKAN_SAVE_GetFromGameData(g_game_data));
    return 0;
}

/* ---- What a rule on battle.code does too (battlecode.c) ---- */

static s32 Do(u32 verb, s32 a, s32 b, s32 c)
{
    s32 values[DO_MOST] = {a, b, c};

    return battle.code != 0 && battle.code->act(verb, values, 3) ? 0 : -1;
}

static s32 CodeValue(u32 state, u32 key, int32_t *out)
{
    if (battle.code == 0 || out == 0) {
        return -1;
    }
    *out = battle.code->read(state, key);
    return 0;
}

static s32 CodeSet(u32 state, u32 key, s32 value)
{
    return battle.code != 0 && battle.code->write(state, key, value) ? 0 : -1;
}

int32_t eidos_battle_var(uint32_t key, int32_t *out) { return CodeValue(STATE_battle_value, key, out); }
int32_t eidos_battle_var_set(uint32_t key, int32_t value) { return CodeSet(STATE_battle_value, key, value); }
int32_t eidos_battle_var_mul(uint32_t key, uint32_t ratio) { return CodeSet(STATE_battle_ratio, key, ratio); }
int32_t eidos_battle_work(uint32_t slot, int32_t *out) { return CodeValue(STATE_battle_work, slot, out); }
int32_t eidos_battle_work_set(uint32_t slot, int32_t value) { return CodeSet(STATE_battle_work, slot, value); }
int32_t eidos_battle_banner(uint32_t id, uint32_t show) { return Do(DO_BANNER, id, show, 0); }
int32_t eidos_battle_line(uint32_t set, uint32_t line, uint32_t id) { return Do(DO_LINE, set, line, id); }
int32_t eidos_battle_heal(uint32_t id, uint32_t amount) { return Do(DO_HEAL, id, amount, 0); }
int32_t eidos_battle_damage(uint32_t id, uint32_t amount) { return Do(DO_DAMAGE, id, amount, 0); }
int32_t eidos_battle_stat(uint32_t id, uint32_t stat, int32_t stages) { return Do(DO_STAT, id, stat, stages); }
int32_t eidos_battle_status(uint32_t id, uint32_t status, uint32_t turns) { return Do(DO_STATUS, id, status, turns); }
int32_t eidos_battle_cure(uint32_t id, uint32_t status) { return Do(DO_CURE, id, status, 0); }
int32_t eidos_battle_types(uint32_t id, uint32_t type1, uint32_t type2) { return Do(DO_TYPES, id, type1, type2); }
int32_t eidos_battle_weather_set(uint32_t weather, uint32_t turns) { return Do(DO_WEATHER, weather, turns, 0); }
int32_t eidos_battle_flinch(uint32_t id, uint32_t chance) { return Do(DO_FLINCH, id, chance, 0); }
int32_t eidos_battle_counter(uint32_t id, uint32_t counter, uint32_t value) { return Do(DO_COUNTER, id, counter, value); }
int32_t eidos_battle_item(uint32_t id, uint32_t item) { return Do(DO_ITEM, id, item, 0); }
int32_t eidos_battle_field_remove(uint32_t kind, uint32_t side, uint32_t id) { return Do(DO_FIELD_REMOVE, kind, side, id); }

int32_t eidos_battle_terrain_start(uint32_t terrain, uint32_t turns, uint32_t ratio, uint32_t hp)
{
    s32 values[DO_MOST] = {terrain, turns, ratio, hp};

    return battle.code != 0 && battle.code->act(DO_TERRAIN, values, 4) ? 0 : -1;
}

int32_t eidos_battle_terrain_end(void) { return Do(DO_TERRAIN_END, 0, 0, 0); }

static s32 Pair(u32 first, int32_t *value, int32_t *turns)
{
    return CodeValue(first, 0, value) == 0 && CodeValue(first + 1, 0, turns) == 0 ? 0 : -1;
}

typedef char turnsFollow[STATE_battle_terrain_turns == STATE_battle_terrain + 1 && STATE_battle_weather_turns == STATE_battle_weather + 1 ? 1 : -1];
int32_t eidos_battle_terrain_get(int32_t *terrain, int32_t *turns) { return Pair(STATE_battle_terrain, terrain, turns); }
int32_t eidos_battle_weather_get(int32_t *weather, int32_t *turns) { return Pair(STATE_battle_weather, weather, turns); }
int32_t eidos_battle_grounded(uint32_t id, int32_t *out) { return CodeValue(STATE_battle_grounded, id, out); }

int32_t eidos_battle_field_add(uint32_t kind, uint32_t side, uint32_t id, const uint16_t *points, uint32_t count)
{
    s32 values[DO_MOST] = {kind, side, id};
    u32 i;

    if (battle.code == 0 || points == 0 || count == 0 || count > DO_MOST - 3) {
        return -1;
    }
    for (i = 0; i < count; i++) {
        values[3 + i] = points[i];
    }
    return battle.code->act(DO_FIELD_ADD, values, 3 + count) ? 0 : -1;
}

/* ---- Texts ---- */

/* A text waits in a window's queue (message.c), which holds as many. */
static u16 texts[TEXTS][UNITS + 1];
static u32 nextText;
extern u32 bw_mod_message_encode(const char *utf8, u16 *out, u32 max_units);

static u32 Text(const char *text)
{
    u16 *to = texts[nextText++ % TEXTS];

    to[bw_mod_message_encode(text, to, UNITS)] = 0xFFFF;
    return ((u32)to - (u32)kenon.ruleTexts) / 2; /* message.c counts from there */
}

static const s32 noValues[9];

void eidos_message(const char *text)
{
    if (text != 0) {
        MessageAdd(Text(text), noValues);
    }
}

int32_t eidos_confirm_ask(const char *text, uint32_t tag, uint32_t *ticket)
{
    u32 made;

    if (text == 0) {
        return -1;
    }
    made = MessageAsk(Text(text), noValues, tag);
    if (ticket != 0) {
        *ticket = made;
    }
    return 0;
}

uint32_t eidos_text_language(void) { return g_pm_language; }

/* ---- What the mod keeps, and its settings and tables ---- */

int32_t eidos_state_store(const void *buf, uint32_t size)
{
    const u8 *from = buf;
    u32 words = (size + 3) / 4, used = 1, was = StoreRead(NAME_STATE, SIZE_KEY), i, k, word;

    if (from == 0 && size != 0) {
        return -1;
    }
    for (i = 0; i < size; i += 4) {
        for (word = 0, k = 0; k < 4 && i + k < size; k++) {
            word |= from[i + k];
        }
        used += word != 0;
    }
    if (!kenon.keepsStore || used > StoreRoom(NAME_STATE)) {
        return -1;
    }
    for (i = 0; i < (was + 3) / 4; i++) { /* first the room */
        StoreWrite(NAME_STATE, i, 0);
    }
    for (i = 0; i < words; i++) {
        for (word = 0, k = 0; k < 4 && i * 4 + k < size; k++) {
            word |= (u32)from[i * 4 + k] << k * 8;
        }
        StoreWrite(NAME_STATE, i, word);
    }
    StoreWrite(NAME_STATE, SIZE_KEY, size);
    return 0;
}

int32_t eidos_state_load(void *buf, uint32_t size)
{
    u32 has = StoreRead(NAME_STATE, SIZE_KEY), i, word = 0;

    if (buf == 0) {
        return -1;
    }
    size = size < has ? size : has;
    for (i = 0; i < size; i++) {
        if (i % 4 == 0) {
            word = StoreRead(NAME_STATE, i / 4);
        }
        ((u8 *)buf)[i] = word >> i % 4 * 8;
    }
    return size;
}

int32_t eidos_state_clear(void) { return eidos_state_store(0, 0); }

/* It is in the game's save, so it is always of the same moment. */
int32_t eidos_state_in_step(void) { return StoreRead(NAME_STATE, SIZE_KEY) != 0 ? 1 : -1; }

static const struct ModName *Named_(const struct ModName *all, const char *name)
{
    for (; name != 0 && all->name != 0; all++) {
        const char *a = all->name, *b = name;

        while (*a != 0 && *a == *b) {
            a++;
            b++;
        }
        if (*a == *b) {
            return all;
        }
    }
    return 0;
}

int32_t eidos_setting_get(const char *key)
{
    const struct ModName *setting = Named_(kenon_mod_settings, key);
    u32 i;

    for (i = 0; setting != 0 && i < kenon.ruleSettingCount; i++) {
        if (kenon.ruleSettings[i].name == setting->value) {
            return StoreRead(setting->value, 0) ^ kenon.ruleSettings[i].start;
        }
    }
    return -1;
}

int32_t eidos_table_get(const char *name, int32_t key, int32_t *out)
{
    const struct ModName *table = Named_(kenon_mod_tables, name);
    const struct RuleTable *t;
    u32 i;

    if (table == 0 || out == 0) {
        return -1;
    }
    t = &kenon.ruleTables[table->value];
    for (i = t->first; i < t->first + t->count; i++) {
        if (kenon.ruleValues[i].key == key) {
            *out = kenon.ruleValues[i].value;
            return 0;
        }
    }
    *out = t->other;
    return 1;
}

/* ---- Time and chance ---- */

static u64 randState = 0x2545F4914F6CDD1Dull; /* eidos's */

void eidos_rand_seed(uint64_t seed) { randState = seed; }

uint32_t eidos_rand_next(void)
{
    u64 z = randState += 0x9E3779B97F4A7C15ull;

    z = (z ^ z >> 30) * 0xBF58476D1CE4E5B9ull;
    z = (z ^ z >> 27) * 0x94D049BB133111EBull;
    return (z ^ z >> 31) >> 32;
}

/* 33.513982 MHz in steps of 64: 64000 / 33513982 as a part of 2^32 */
uint64_t eidos_ticks_ms(void) { return OS_GetTick() * 8201887 >> 32; }

/* ---- One game alone ---- */

uint32_t eidos_event_player(void) { return 0; }

/* ---- Not in a ROM: these answer with a failure, and the export names them.
 * tools/rom-code.py makes them from these lists. ---- */
/* fails: script override shared_get shared_set shared_add shared_cas confirm session_host session_join session_send
 * mon_export mon_import mystery_card_add save_send state_info state_dir vfs_member_set vfs_member_clear vfs_member_get
 * text_get text_set script_run type_chart_set type_chart_get text_input mod_file_write mod_file_read mod_file_list
 * mod_file_delete world_create world_owner world_join world_checks world_read ap_link ap_send ap_read peer_position
 * townmap_marker_set townmap_marker_clear mode_get setting_text player_name mode_code tracker_set web_request web_read
 * time_utc game_hash popup setting_show setting_set_text hardcore_allowed string_get string_language battle_mon */
/* nothing: original session_leave on_session avatar_create avatar_move avatar_delete panel_set panel_clear timer_start
 * timer_stop timer_ms split run_restart on_command publish input_press on_save_received world_leave */
