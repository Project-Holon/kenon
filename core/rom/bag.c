/*
 * part: rules
 * What the player's things do: item.add, money.change, shop.buy, item.usable,
 * move.forget, dex.register, badge.get, flag.set, season.change, save.begin
 * and save.done, as eidos's sdk/mod_event_items.c, mod_event_v6.c and
 * mod_event_field.c.
 */
#include "rules.h"

struct BagSlot;
struct EventWork;
struct GameData;
struct MiscSave;
struct MyItem;
struct PokedexSave;
struct SaveControl;

extern u32 MYITEM_SAVEDATA_AddItem(struct MyItem *bag, u32 item, u32 count, u32 heap);
extern u32 MYITEM_SAVEDATA_GetPocketOfItem(struct MyItem *bag, u32 item, struct BagSlot **slots, u32 *count, u32 heap);
extern u32 MISC_AddMoney(struct MiscSave *misc, u32 amount);
extern u32 MISC_SubMoney(struct MiscSave *misc, u32 amount);
extern u32 MISC_GetMoney(struct MiscSave *misc);
extern void MISC_SetBadge(struct MiscSave *misc, u32 badge);
extern u32 MISC_CountBadges(struct MiscSave *misc);
extern void ZONEDATA_SetEventFlag(struct EventWork *work, int flag);
extern u32 FILE_UTIL_IsHmMove(u32 move);
extern void COMM_PLAYER_SUPPORT_SetSeason(struct GameData *game, s32 season);
extern int SAVE_CONTROL_StartSave(struct SaveControl *save);
extern u32 SAVE_CONTROL_MainSave(struct SaveControl *save);
extern void ZUKAN_SAVE_RegisterCaught(struct PokedexSave *save, struct PokemonParam *mon);
extern void ZUKAN_SAVE_RegisterSeen(struct PokedexSave *save, struct PokemonParam *mon);
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 more);

/* Where an item comes from. */
enum { OTHER, SCRIPT, GIFT, PURCHASE, BATTLE, RETURN, REWARD };

static u32 Add(struct MyItem *bag, u32 item, u32 count, u32 heap, u32 source)
{
    struct BagSlot *slots;
    u32 room;
    struct Event_item_add e = {{0}};

    e.item = item;
    e.count = count;
    e.pocket = MYITEM_SAVEDATA_GetPocketOfItem(bag, item, &slots, &room, heap);
    e.source = source;
    Fire(EVENT_item_add, &e, sizeof e);
    return MYITEM_SAVEDATA_AddItem(bag, item, e.count, heap);
}

/* call: ov021 SCRCMD_AddItem MYITEM_SAVEDATA_AddItem 1 */
u32 new_ScriptItem(struct MyItem *bag, u32 item, u32 count, u32 heap)
{
    return Add(bag, item, count, heap, SCRIPT);
}

/* call: ov021 SCRCMD_POKEMON_FLD_ReceiveGiftItem MYITEM_SAVEDATA_AddItem 1 */
/* call: ov021 PDW_POSTMAN_ReceiveItems MYITEM_SAVEDATA_AddItem 1 */
u32 new_GiftItem(struct MyItem *bag, u32 item, u32 count, u32 heap)
{
    return Add(bag, item, count, heap, GIFT);
}

/* call: ov021 SCRCMD_PROC_FLD_StepShop MYITEM_SAVEDATA_AddItem 1 */
/* call: ov021 SCRCMD_PROC_FLD_StepShop MYITEM_SAVEDATA_AddItem 2 */
/* call: ov018 EVENT_COMM_COMMON_ItemPurchaseEventMain MYITEM_SAVEDATA_AddItem 1 */
u32 new_BoughtItem(struct MyItem *bag, u32 item, u32 count, u32 heap)
{
    return Add(bag, item, count, heap, PURCHASE);
}

/* call: ov093 BTL_MAIN_AddItemToBag MYITEM_SAVEDATA_AddItem 1 */
u32 new_BattleItem(struct MyItem *bag, u32 item, u32 count, u32 heap)
{
    return Add(bag, item, count, heap, BATTLE);
}

/* call: ov091 POKELIST_ReturnBagItem MYITEM_SAVEDATA_AddItem 1 */
/* call: ov170 BOX2_SEQ_StateUseItem MYITEM_SAVEDATA_AddItem 1 */
/* call: ov170 BOX2_SEQ_StateUseItemMenu MYITEM_SAVEDATA_AddItem 1 */
u32 new_ReturnedItem(struct MyItem *bag, u32 item, u32 count, u32 heap)
{
    return Add(bag, item, count, heap, RETURN);
}

/* call: ov010 SCRCMD_SYMBOL_ViewEventMain MYITEM_SAVEDATA_AddItem 1 */
/* call: ov018 EVENT_COMM_COMMON_MissionResultEventMain MYITEM_SAVEDATA_AddItem 1 */
u32 new_RewardItem(struct MyItem *bag, u32 item, u32 count, u32 heap)
{
    return Add(bag, item, count, heap, REWARD);
}

/* wraps: all MYITEM_SAVEDATA_AddItem */
u32 around_MYITEM_SAVEDATA_AddItem(struct MyItem *bag, u32 item, u32 count, u32 heap)
{
    return Add(bag, item, count, heap, OTHER);
}

/* Where money comes from or goes. */
enum { MONEY_SCRIPT = 1, MONEY_PURCHASE, MONEY_SALE, MONEY_BATTLE };

static u32 Money(struct MiscSave *misc, s32 amount, u32 source)
{
    struct Event_money_change e = {{0}};

    e.delta = amount;
    e.before = MISC_GetMoney(misc);
    e.source = source;
    Fire(EVENT_money_change, &e, sizeof e);
    if (amount < 0) {
        return MISC_SubMoney(misc, e.delta < 0 ? -e.delta : 0);
    }
    return MISC_AddMoney(misc, e.delta > 0 ? e.delta : 0);
}

/* call: ov010 SCRCMD_PROC_AddMoney MISC_AddMoney 1 */
/* call: ov021 SCRCMD_POKEMON_FLD_AddTableValueToMoney MISC_AddMoney 1 */
u32 new_ScriptGives(struct MiscSave *misc, u32 amount)
{
    return Money(misc, amount, MONEY_SCRIPT);
}

/* call: ov070 ITEMMENU_TaskSellConfirmInput MISC_AddMoney 1 */
u32 new_ShopGives(struct MiscSave *misc, u32 amount)
{
    return Money(misc, amount, MONEY_SALE);
}

/* call: ov092 EVENT_BATTLE_RETURN_Main MISC_AddMoney 1 */
u32 new_BattleGives(struct MiscSave *misc, u32 amount)
{
    return Money(misc, amount, MONEY_BATTLE);
}

/* call: ov010 SCRCMD_PROC_SubMoney MISC_SubMoney 1 */
u32 new_ScriptTakes(struct MiscSave *misc, u32 amount)
{
    return Money(misc, -amount, MONEY_SCRIPT);
}

/* call: ov021 SCRCMD_PROC_FLD_PayPrice MISC_SubMoney 1 */
/* call: ov018 EVENT_COMM_COMMON_ItemPurchaseEventMain MISC_SubMoney 1 */
u32 new_ShopTakes(struct MiscSave *misc, u32 amount)
{
    return Money(misc, -amount, MONEY_PURCHASE);
}

/* call: ov092 EVENT_BATTLE_RETURN_Main MISC_SubMoney 1 */
u32 new_BattleTakes(struct MiscSave *misc, u32 amount)
{
    return Money(misc, -amount, MONEY_BATTLE);
}

struct ShopWork {
    u8 state, next;
    u8 spare002[0x1FA];
    u16 item; /* 0x1FC */
    u32 price; /* 0x200 */
};
CHECK(shop_price, __builtin_offsetof(struct ShopWork, price) == 0x200);
#define BACK_TO_LIST 4

extern void SCRCMD_PROC_FLD_PickQuantityOutcome(struct ShopWork *shop);

/* wraps: ov021 SCRCMD_PROC_FLD_PickQuantityOutcome */
void around_SCRCMD_PROC_FLD_PickQuantityOutcome(struct ShopWork *shop)
{
    struct Event_shop_buy e = {{0}};

    e.item = shop->item;
    e.price = shop->price;
    if (Fire(EVENT_shop_buy, &e, sizeof e)) {
        shop->state = shop->next = BACK_TO_LIST;
        return;
    }
    shop->price = e.price;
    SCRCMD_PROC_FLD_PickQuantityOutcome(shop);
}

#define GRACIDEA 466
#define NOWHERE 0xFF

extern int PLIST_DEMO_CanUseGracidea(void *work, struct PokemonParam *mon);

/* wraps: ov091 PLIST_DEMO_CanUseGracidea */
int around_PLIST_DEMO_CanUseGracidea(void *work, struct PokemonParam *mon)
{
    struct Event_item_usable e = {{0}};
    struct MonRef ref = {0, MON_PARTY, 0, 0, NOWHERE};

    NameInParty(&ref, mon);
    e.item = GRACIDEA;
    e.slot = ref.slot;
    e.usable = PLIST_DEMO_CanUseGracidea(work, mon) == 1;
    Fire(EVENT_item_usable, &e, sizeof e);
    return e.usable != 0;
}

/* wraps: all FILE_UTIL_IsHmMove */
u32 around_FILE_UTIL_IsHmMove(u32 move)
{
    struct Event_move_forget e = {{0}};

    e.move = move;
    e.allowed = FILE_UTIL_IsHmMove(move) == 0;
    Fire(EVENT_move_forget, &e, sizeof e);
    return e.allowed == 0;
}

static void Registers(struct PokemonParam *mon, u32 caught)
{
    struct Event_dex_register e = {{0}};

    if (Wants(EVENT_dex_register)) {
        e.species = POKE_TOOL_GetPartyValue(mon, 5, 0);
        e.caught = caught;
        Fire(EVENT_dex_register, &e, sizeof e);
    }
}

/* wraps: all ZUKAN_SAVE_RegisterCaught */
void around_ZUKAN_SAVE_RegisterCaught(struct PokedexSave *save, struct PokemonParam *mon)
{
    Registers(mon, 1);
    ZUKAN_SAVE_RegisterCaught(save, mon);
}

/* wraps: all ZUKAN_SAVE_RegisterSeen */
void around_ZUKAN_SAVE_RegisterSeen(struct PokedexSave *save, struct PokemonParam *mon)
{
    Registers(mon, 0);
    ZUKAN_SAVE_RegisterSeen(save, mon);
}

/* wraps: all MISC_SetBadge */
void around_MISC_SetBadge(struct MiscSave *misc, u32 badge)
{
    struct Event_badge_get e = {{0}};

    MISC_SetBadge(misc, badge);
    e.badge = badge;
    e.count = MISC_CountBadges(misc);
    Fire(EVENT_badge_get, &e, sizeof e);
}

/* wraps: all ZONEDATA_SetEventFlag */
void around_ZONEDATA_SetEventFlag(struct EventWork *work, int flag)
{
    struct Event_flag_set e = {{0}};

    e.flag = flag;
    e.value = 1;
    Fire(EVENT_flag_set, &e, sizeof e);
    ZONEDATA_SetEventFlag(work, flag);
}

/* leaves: season_change pad */
/* wraps: all COMM_PLAYER_SUPPORT_SetSeason */
void around_COMM_PLAYER_SUPPORT_SetSeason(struct GameData *game, s32 season)
{
    struct Event_season_change e = {{0}};

    e.clock_season = e.season = season;
    Fire(EVENT_season_change, &e, sizeof e);
    COMM_PLAYER_SUPPORT_SetSeason(game, e.season < 4 ? e.season : season);
}

/* wraps: all SAVE_CONTROL_StartSave */
int around_SAVE_CONTROL_StartSave(struct SaveControl *save)
{
    struct Event_save_begin e = {{0}};

    if (Wants(EVENT_save_begin)) {
        e.play_seconds = StateRead(STATE_play_seconds, 0, 0);
        e.zone = StateRead(STATE_zone, 0, 0);
        Fire(EVENT_save_begin, &e, sizeof e);
    }
    return SAVE_CONTROL_StartSave(save);
}

#define SAVED 2

/* The game asks in every frame until it is done. */
/* wraps: all SAVE_CONTROL_MainSave */
u32 around_SAVE_CONTROL_MainSave(struct SaveControl *save)
{
    u32 done = SAVE_CONTROL_MainSave(save);
    struct Event_save_done e = {{0}};

    if (done >= SAVED && Wants(EVENT_save_done)) {
        e.play_seconds = StateRead(STATE_play_seconds, 0, 0);
        e.zone = StateRead(STATE_zone, 0, 0);
        e.ok = done == SAVED;
        Fire(EVENT_save_done, &e, sizeof e);
    }
    return done;
}
