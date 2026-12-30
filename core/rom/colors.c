/*
 * Move colors and Effect colors (core/rom/options.c), in the box that tells
 * what goes on in a battle. The game's texts can change color on the way: a
 * tag with the letters', their shadow's and the ground's place in the box's
 * colors. Neither the box nor its text uses places 13 and 14.
 */
#include "kenon.h"

struct Text {
    u16 room, length;
    u32 mark;
    u16 letters[1];
};

struct Words {
    u32 count, heap;
    struct {
        u32 tag[2];
        struct Text *text;
    } * slots;
};

struct Flow {
    void *server, *battle, *sides, *commands;
};

extern struct {
    void *battle, *party;
    struct Words *words;
} gBtlMsgState;

extern void WORDSET_SetSlotFromMsgCB(struct Words *words, u32 slot, u32 move);
extern void MSGDATA_ReadString(void *bank, u32 line, struct Text *text);
extern void STRBUF_SetStringN(struct Text *text, const u16 *letters, u32 count);
extern u32 WAZA_TOOL_GetParam(u32 move, u32 param);
extern void *BTLV_EFFECT_GetPalanm(void);
extern void PALANM_CopyToSlot(void *palettes, const void *from, u32 slot, u32 place, u16 bytes);

struct Message;
extern void BTLV_CORE_BuildMessage(struct Message *message, struct Text *to);
extern void BTL_MSG_FormatWithSide(struct Text *to, u16 id, u32 *args);
extern void BTL_MSG_DispatchTagged(struct Text *to, u16 id, u32 *args);
extern void BTL_SERVER_CMD_PushVariable(void *queue, u8 command, ...);
extern u8 BTL_POKEPARAM_GetPokeId(const void *mon);

#define END 0xFFFF0000u /* of a command's numbers */
#define TAG 6
#define MOST 256

static const u16 colored[TAG] = {0xF000, 0xBD00, 3, 13, 14, 12}, plain[TAG] = {0xF000, 0xBD00, 3, 1, 9, 12};

/* The text is for the box, not for a button of the lower screen. */
static u8 forTheBox;

static void SetColor(u32 color)
{
    u16 both[2];

    both[0] = color;
    both[1] = color >> 1 & 0x3DEF;
    PALANM_CopyToSlot(BTLV_EFFECT_GetPalanm(), both, 0, 13, sizeof both);
}

/* Colors `count` letters from `at` on. */
static void Paint(struct Text *text, u32 at, u32 count)
{
    u16 all[MOST];
    u32 from, to = 0;
    int i;

    if (text->length + 2 * TAG >= text->room || text->length + 2 * TAG >= MOST) {
        return;
    }
    for (from = 0; from <= text->length; from++) {
        if (from == at || from == at + count) {
            for (i = 0; i < TAG; i++) {
                all[to++] = from == at ? colored[i] : plain[i];
            }
        }
        all[to++] = from < text->length ? text->letters[from] : 0xFFFF;
    }
    STRBUF_SetStringN(text, all, to);
}

static int MoveColor(u32 move)
{
    u32 type = WAZA_TOOL_GetParam(move, 0);

    if (!OptionValue(OPTION_MOVE_COLORS) || type >= kenon.typeColorCount) {
        return 0;
    }
    SetColor(kenon.typeColors[type]);
    return 1;
}

/* A move named in a message. */
/* call: ov093 BTL_MSG_ExpandTags WORDSET_SetSlotFromMsgCB 1 */
void new_SetSlotToColoredMove(struct Words *words, u32 slot, u32 move)
{
    WORDSET_SetSlotFromMsgCB(words, slot, move);
    if (forTheBox && MoveColor(move)) {
        struct Text *name = words->slots[slot].text;

        Paint(name, 0, name->length);
    }
}

/* Each move has three lines that say it is used, and its name is a part of
 * them. A line that spells it another way stays as it is. */
/* call: ov093 BTL_MSG_BuildItemUse MSGDATA_ReadString 1 */
void new_ReadLineOfUsedMove(void *bank, u32 line, struct Text *text)
{
    struct Text *name;
    u32 at, i;

    MSGDATA_ReadString(bank, line, text);
    if (!OptionValue(OPTION_MOVE_COLORS)) {
        return;
    }
    WORDSET_SetSlotFromMsgCB(gBtlMsgState.words, 1, line / 3);
    name = gBtlMsgState.words->slots[1].text;
    for (at = 0; name->length != 0 && at + name->length <= text->length; at++) {
        for (i = 0; i < name->length && text->letters[at + i] == name->letters[i]; i++) {
        }
        if (i == name->length) {
            if (MoveColor(line / 3)) {
                Paint(text, at, i);
            }
            return;
        }
    }
}

/* call: ov093 BTLV_CORE_BuildAndPrintMessage BTLV_CORE_BuildMessage 1 */
/* call: ov093 BTLV_CORE_BuildAndPrintMessageFlag BTLV_CORE_BuildMessage 1 */
/* call: ov093 BTLV_CORE_BuildAndPrintMessageNow BTLV_CORE_BuildMessage 1 */
void new_BuildMessageForTheBox(struct Message *message, struct Text *to)
{
    forTheBox = 1;
    BTLV_CORE_BuildMessage(message, to);
    forTheBox = 0;
}

/*
 * How well a type did goes with its message as one more number, after the
 * Pokemon it names: 0 no effect, 1 a quarter, 2 a half, 4 twice, 5 four times.
 */
#define RGB(r, g, b) ((r) >> 3 | (g) >> 3 << 5 | (b) >> 3 << 10)

static void Effect(struct Text *text, const u32 *args, int named, u32 without)
{
    static const u16 colors[6] = {
        RGB(0xE8, 0xDC, 0xC0), RGB(0xD9, 0x48, 0x5A), RGB(0xFF, 0xB3, 0xC1), 0, RGB(0x7F, 0xD9, 0x8C), RGB(0x7D, 0xB3, 0xFF),
    };
    u32 effect = without;
    int i;

    if (!OptionValue(OPTION_EFFECT_COLORS)) {
        return;
    }
    for (i = 0; args != 0 && without != 0 && i <= named && args[i] != END; i++) {
        if (i == named && args[i] < 6) {
            effect = args[i];
        }
    }
    SetColor(colors[effect]);
    Paint(text, 0, text->length);
}

/* call: ov093 BTLV_CORE_PrintSideMessage BTL_MSG_FormatWithSide 1 */
void new_FormatForTheBox(struct Text *to, u16 id, u32 *args)
{
    forTheBox = 1;
    BTL_MSG_FormatWithSide(to, id, args);
    forTheBox = 0;
    if (id == 78 || id == 79) {
        Effect(to, args, 0, id == 78 ? 4 : 2);
    }
}

/* call: ov093 BTLV_CORE_PrintTaggedMessage BTL_MSG_DispatchTagged 1 */
void new_TaggedForTheBox(struct Text *to, u16 id, u32 *args)
{
    forTheBox = 1;
    BTL_MSG_DispatchTagged(to, id, args);
    forTheBox = 0;
    if (id == 210) {
        Effect(to, args, 0, 0);
    } else if (id >= 6 && id <= 21 && id % 3 == 0) {
        Effect(to, args, id / 3 - (id < 15 ? 1 : 4), id < 15 ? 4 : 2); /* on one, two or three */
    }
}

/* replaces: ov093 BTL_SERVER_FLOW_PushEffectivenessMessage */
void new_BTL_SERVER_FLOW_PushEffectivenessMessage(struct Flow *flow, int effect)
{
    if (effect != 3) {
        BTL_SERVER_CMD_PushVariable(flow->commands, 0x5A, effect > 3 ? 78 : 79, effect, END);
    }
}

/* One message for the Pokemon it did well on and one for those that resist.
 * Of several the strongest counts. */
static void Push(void *queue, u32 count, const int *effects, void **mons, int well)
{
    u32 i, n = 0, all[4] = {END, END, END, END};
    int most = 3;

    for (i = 0; i < count; i++) {
        if (well ? effects[i] > 3 : effects[i] < 3) {
            all[n++] = BTL_POKEPARAM_GetPokeId(mons[i]);
            most = (well ? effects[i] > most : effects[i] < most) ? effects[i] : most;
        }
    }
    if (n != 0) {
        all[n] = most;
        BTL_SERVER_CMD_PushVariable(queue, 0x5B, (well ? 3 : 12) + 3 * n, all[0], all[1], n > 1 ? all[2] : END, n > 2 ? all[3] : END, END);
    }
}

/* replaces: ov093 BTL_SERVER_FLOW_PushEffectivenessMessageList */
void new_BTL_SERVER_FLOW_PushEffectivenessMessageList(struct Flow *flow, u32 count, const int *effects, void **mons, int each)
{
    int well = 3, badly = 3;
    u32 i;

    if (each) {
        Push(flow->commands, count, effects, mons, 1);
        Push(flow->commands, count, effects, mons, 0);
        return;
    }
    for (i = 0; i < count; i++) {
        well = effects[i] > well ? effects[i] : well;
        badly = effects[i] < badly ? effects[i] : badly;
    }
    new_BTL_SERVER_FLOW_PushEffectivenessMessage(flow, well > 3 ? well : badly);
}
