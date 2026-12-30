/*
 * The settings a mod adds to the game's Options screen, and instant text.
 *
 * The screen gets more pages, as in eidos: the sixth bar under the list,
 * empty in the game, names the page between two arrows. A touch on an arrow,
 * or L and R, turns the page. The first page is the game's own.
 *
 * The values sit in the two spare bytes the game saves with its options, as
 * the difference to what the mod starts with: a save made without them has
 * the mod's own. The screen keeps, compares and writes them with the game's
 * five, so its question before changes are lost is about them too. A setting
 * of the mod's own, which its rules read, is in the store (store.c) the same way.
 *
 * The Japanese screen has other rows. It gets no pages, and the settings stay
 * as the mod starts them (tools/rom-code.py, NOT_JAPANESE).
 * uses: ov068
 */
#include "rules.h"

struct Config {
    u16 game, ours;
};

extern void *sMsgSpeedSaveControl;
extern struct Config *SYSTEM_DATA_GetConfig(void *save);

static u32 Mask(const struct Option *o)
{
    return (1u << o->bits) - 1;
}

static u32 Value(const struct Option *o, u32 saved)
{
    u32 value = o->store ? (u32)((StoreRead(o->store, 0) ^ (o->least + o->start)) - o->least) : (saved >> o->bit & Mask(o)) ^ o->start;

    return value < o->count ? value : o->start;
}

/* A setting's value, 0 when the mod does not have it. */
u32 OptionValue(u32 id)
{
    u32 i;

    for (i = 1; i < kenon.optionCount; i++) {
        const struct Option *o = &kenon.options[i];

        if (o->id == id) {
            struct Config *config = sMsgSpeedSaveControl != 0 ? SYSTEM_DATA_GetConfig(sMsgSpeedSaveControl) : 0;

            return Value(o, config != 0 ? config->ours : 0);
        }
    }
    return 0;
}

/*
 * replaces: arm9 PRINTSYS_SplitWait
 * Every text that types itself gets its speed here. 255 letters a frame is a
 * whole page, and the page still waits for the button.
 */
void new_PRINTSYS_SplitWait(int wait, u8 *speed)
{
    if (OptionValue(OPTION_INSTANT_TEXT)) {
        wait = -255;
    }
    speed[0] = wait >= 0 ? wait : 0;
    speed[1] = wait >= 0 ? 1 : -wait;
}

/* ---- the screen's own records (overlay 68) ---- */

enum { ROWS = 5, CONFIRM = 5, CANCEL = 6, MARKERS = 11, LABELS = 16 };
enum {
    IN_TOUCH = 3, IN_UP, IN_DOWN, IN_RIGHT, IN_LEFT, IN_CONFIRM, IN_CANCEL, IN_HOLD_UP, IN_HOLD_DOWN, IN_X,
    IN_KEY = 14
};
#define KEY_R 0x100
#define KEY_L 0x200
#define SE_CURSOR 0x548
#define HEAP 0x1C

struct Settings {
    u8 values[ROWS], last;
    u16 ours; /* spare in the game */
    struct Config *config;
};

struct List {
    u16 main, sub;
    int cursor;
    void *markers[MARKERS];
    int scrollY;
    u32 repeat, trail, spare;
    struct Settings settings;
    int redraw, highlight;
};
CHECK(option_list, sizeof(void *) != 4 || __builtin_offsetof(struct List, highlight) == 0x54);

struct TextBox {
    void *bank, *font, *stream, *tasks, *window, *text;
    u16 fill, heap;
    void *printWindow;
    u8 printing, spare[3];
    void *queue;
    u32 mode;
};

struct Point {
    int x, y;
};

struct Place {
    u16 x, y;
};

extern const u8 gOptionMenuRowPalettes[];
extern int OPTION_MENU_GetInputCommand(const void *input);
extern void OPTION_MENU_GetInputPoint(const void *input, int which, struct Point *out);
extern void OPTION_MENU_RestartScreenBlink(void *screen);
extern void *OPTION_MENU_GetScreenWindow(void *screen, int index);
extern int OPTION_MENU_IsTextDone(struct TextBox *box);
extern void OPTION_MENU_ShiftInputTrail(struct List *list);
extern void OPTION_MENU_ScrollList(struct List *list, int delta, int min, int max);
extern void OPTION_MENU_DrawList(struct List *list, int highlight);
extern void OPTION_MENU_UpdateList(struct List *list, const void *input, struct TextBox *help, void *screen, void *buttons);
extern void OPTION_MENU_ExitList(struct List *list);
extern void OPTION_MENU_InitSettings(struct Settings *settings, struct Config *config);

extern void CONFIG_SetTextSpeed(struct Config *config, u32 value);
extern void CONFIG_SetBattleScene(struct Config *config, u32 value);
extern void CONFIG_SetBattleStyle(struct Config *config, u32 value);
extern void CONFIG_SetSoundMode(struct Config *config, u32 value);
extern void CONFIG_SetButtonMode(struct Config *config, u32 value);
extern int GF_STANDARD_CompareBytes(const void *a, const void *b, u32 size);

extern u32 BG_SYS_GetScrollY(u32 layer);
extern void BG_SYS_FillTileMap(u8 layer, u8 x, u8 y, u8 w, u8 h, u8 palette);
extern void BG_SYS_MarkTileDirty(u32 layer);
extern void BG_SYS_SetPlaneVisible(u8 layer, u8 on);
extern void CLACT_ChangeActorAnimSeq(void *actor, u16 sequence);
extern void CLACT_AddActorSurfacePos(void *actor, const struct Place *place, u32 which);
extern u32 KEY_GetTrg(void);
extern u8 UI_GetInputMode(void);
extern void UI_SetInputMode(u32 mode);
extern void GFL_USE_PlaySeDefaultVolume(u32 sound);
extern void *STRBUF_Create(u32 room, u32 heap);
extern void STRBUF_SetStringN(void *text, const u16 *letters, u32 count);
extern void STRBUF_Delete(void *text);
extern void *BMP_WIN_Create(u32 layer, u32 x, u32 y, u8 w, u8 h, u8 palette, u8 from);
extern u32 BMP_WIN_Delete(void *window);
extern void *BMP_WIN_GetBmp(void *window);
extern void BMP_WIN_TransferChars(void *window);
extern void BMP_WIN_MakeScreen(void *window);
extern void BMP_WIN_ClearScreen(void *window);
extern u8 BMP_WIN_GetBgLayer(void *window);
extern void BMP_Clear(void *bitmap, u8 color);
extern void BMP_FillRect(void *bitmap, u32 x, u32 y, u32 w, u16 h, u8 color);
extern void PRINTSYS_Print(void *bitmap, s16 x, s16 y, void *text, void *font);
extern void PRINTSYS_PrintQue(void *queue, void *bitmap, u32 x, s16 y, void *text, void *font);
extern void PRINTSYS_PrintStreamDelete(void *stream);
extern u32 PRINTSYS_MeasureWidestLine(void *text, void *font, u32 spacing);

/* ---- the pages ---- */

/* The game's columns: two choices, or a word between two arrows. In tiles,
 * then in pixels the marker and where a touch counts. */
#define ROW_Y(r) (5 + 3 * (r))
#define BAR ROWS
#define TEXT_MOST 96
#define OWN_MOST 64 /* settings of the mod's own, OWN in romoptions.rs */
#define NUMBER 0 /* no names: its value */

static const u8 choiceTile[2] = {15, 24}, choiceMarker[2] = {120, 192}, choiceTouch[3] = {112, 184, 255};
static const u8 stepTile[3] = {14, 17, 26}, stepWide[3] = {3, 9, 3}, stepTouch[4] = {112, 136, 208, 255};

/* The Bag's pocket arrow: 1 is the arrow and 2 its outline. */
static const u8 arrow[12][16] = {
    "\0\0\0\0\0\2\2\0\0\0\0\0\2\2\0", "\0\0\0\0\2\1\1\2\0\0\0\2\1\1\2",
    "\0\0\0\2\1\1\1\2\0\0\2\1\1\1\2", "\0\0\2\1\1\1\2\0\0\2\1\1\1\2\0",
    "\0\2\1\1\1\2\0\0\2\1\1\1\2\0\0", "\2\1\1\1\2\0\0\2\1\1\1\2\0\0\0",
    "\2\1\1\1\2\0\0\2\1\1\1\2\0\0\0", "\0\2\1\1\1\2\0\0\2\1\1\1\2\0\0",
    "\0\0\2\1\1\1\2\0\0\2\1\1\1\2\0", "\0\0\0\2\1\1\1\2\0\0\2\1\1\1\2",
    "\0\0\0\0\2\1\1\2\0\0\0\2\1\1\2", "\0\0\0\0\0\2\2\0\0\0\0\0\2\2\0",
};

struct Window {
    void *window;
    u8 x, y, w, h;
};

static struct {
    void *screen, *font;
    int page; /* 0 is the game's */
    struct Window label[ROWS], choice[ROWS][3], bar[3];
    u8 lit[2]; /* frames an arrow stays bright */
    const struct Settings *saved; /* the screen's copy from before, */
    s32 before[OWN_MOST];         /* and of the mod's own settings */
} at;

/* The mod's own settings, one after the other. */
static const struct Option *Own(u32 n)
{
    u32 i;

    for (i = 1; i < kenon.optionCount; i++) {
        if (kenon.options[i].store != 0 && n-- == 0) {
            return &kenon.options[i];
        }
    }
    return 0;
}

/* Two choices next to each other, on and off, or one between arrows. */
static int IsSwitch(const struct Option *o)
{
    return o->count == 2 && (o->store == 0 || o->bits != 0);
}

/* The mod's settings come in pages, one after the other. */
static int Count(int page)
{
    u32 i;
    int n = 0;

    for (i = 1; i < kenon.optionCount; i++) {
        n += kenon.options[i].page == page;
    }
    return n;
}

static const struct Option *Row(int page, int row)
{
    const struct Option *o = kenon.options + 1;

    while (o->page != page) {
        o++;
    }
    return o + row;
}

static int Pages(void)
{
    return kenon.options[kenon.optionCount - 1].page + 1;
}

static const u16 *Text(u16 from)
{
    return (const u16 *)((const u8 *)kenon.options + from);
}

static u32 Length(const u16 *text)
{
    u32 n = 0;

    while (text[n++] != 0xFFFF && n < TEXT_MOST) {
    }
    return n;
}

static void Show(struct Window *w)
{
    BMP_WIN_TransferChars(w->window);
    BMP_WIN_MakeScreen(w->window);
    BG_SYS_MarkTileDirty(BMP_WIN_GetBgLayer(w->window));
}

static void *Open(struct Window *w, int x, int y, int wide)
{
    void *bitmap;

    w->x = x;
    w->y = y;
    w->w = wide;
    w->h = 2;
    w->window = BMP_WIN_Create(1, x, y, wide, 2, 0, 1);
    bitmap = BMP_WIN_GetBmp(w->window);
    BMP_Clear(bitmap, 0);
    return bitmap;
}

static void Close(struct Window *w)
{
    if (w->window != 0) {
        BMP_WIN_ClearScreen(w->window);
        BG_SYS_MarkTileDirty(BMP_WIN_GetBgLayer(w->window));
        BMP_WIN_Delete(w->window);
        w->window = 0;
    }
}

static u16 NameOf(const struct Option *o, u32 value)
{
    return Text(o->names)[value];
}

static void WriteLetters(struct Window *w, int x, int y, int wide, const u16 *letters, int centred)
{
    u32 count = Length(letters);
    void *bitmap = Open(w, x, y, wide), *string = STRBUF_Create(TEXT_MOST + 1, HEAP);
    int pad = 0;

    STRBUF_SetStringN(string, letters, count);
    if (centred) {
        pad = (wide * 8 - (int)PRINTSYS_MeasureWidestLine(string, at.font, 0)) / 2;
    }
    PRINTSYS_Print(bitmap, pad > 0 ? pad : 0, 0, string, at.font);
    STRBUF_Delete(string);
    Show(w);
}

static void Write(struct Window *w, int x, int y, int wide, u16 text, int centred)
{
    WriteLetters(w, x, y, wide, Text(text), centred);
}

static void Arrow(struct Window *w, int x, int y, int right)
{
    void *bitmap = Open(w, x, y, 2);
    int r, c;

    for (r = 0; r < 12; r++) {
        for (c = 0; c < 16; c++) {
            int dot = arrow[r][right ? 15 - c : c];

            if (dot) {
                BMP_FillRect(bitmap, c, r + 2, 1, 1, 16 - dot); /* the letters' colors */
            }
        }
    }
    Show(w);
}

static void Color(const struct List *list, const struct Window *w, int palette)
{
    if (w->window != 0) {
        BG_SYS_FillTileMap(list->main, w->x, w->y, w->w, w->h, palette);
    }
}

static void ColorBar(const struct List *list)
{
    Color(list, &at.bar[1], 0);
    Color(list, &at.bar[0], at.lit[0] ? 0 : 3);
    Color(list, &at.bar[2], at.lit[1] ? 0 : 3);
    BG_SYS_MarkTileDirty(list->main);
}

static void Name(void)
{
    Close(&at.bar[1]);
    Write(&at.bar[1], 4, ROW_Y(BAR), 24, at.page ? Row(at.page, 0)->title : kenon.options[0].title, 1);
}

static void Word(const struct List *list, int row)
{
    const struct Option *o = Row(at.page, row);
    u32 value = Value(o, list->settings.ours), left;
    s32 number = o->least + (s32)value;
    u16 digits[12], *first = digits + 11;

    Close(&at.choice[row][1]);
    if (o->names != NUMBER) {
        Write(&at.choice[row][1], stepTile[1], ROW_Y(row), stepWide[1], NameOf(o, value), 1);
        return;
    }
    *first = 0xFFFF;
    left = number < 0 ? 0u - (u32)number : (u32)number;
    do {
        *--first = '0' + left % 10;
        left /= 10;
    } while (left != 0);
    if (number < 0) {
        *--first = '-';
    }
    WriteLetters(&at.choice[row][1], stepTile[1], ROW_Y(row), stepWide[1], first, 1);
}

static void Build(const struct List *list)
{
    int r, c;

    for (r = 0; r < Count(at.page); r++) {
        const struct Option *o = Row(at.page, r);

        Write(&at.label[r], 1, ROW_Y(r), 13, o->label, 0);
        if (!IsSwitch(o)) {
            Arrow(&at.choice[r][0], stepTile[0], ROW_Y(r), 0);
            Arrow(&at.choice[r][2], stepTile[2] + 1, ROW_Y(r), 1);
            Word(list, r);
            continue;
        }
        for (c = 0; c < 2; c++) { /* on, then off */
            Write(&at.choice[r][c], choiceTile[c], ROW_Y(r), 8, NameOf(o, 1 - c), 0);
        }
    }
}

static void Drop(void)
{
    int r, c;

    for (r = 0; r < ROWS; r++) {
        Close(&at.label[r]);
        for (c = 0; c < 3; c++) {
            Close(&at.choice[r][c]);
        }
    }
}

static void Mark(void *marker, int x, int y, int sequence)
{
    struct Place place = {x, y};

    CLACT_AddActorSurfacePos(marker, &place, 0);
    CLACT_ChangeActorAnimSeq(marker, sequence);
}

static void Draw(struct List *list, int highlight)
{
    int r, c, count = Count(at.page), used = 0, base = ((int)BG_SYS_GetScrollY(list->sub) + 20) / 24;

    if (list->cursor >= ROWS) {
        highlight = 0;
    }
    list->highlight = highlight;
    BG_SYS_FillTileMap(list->sub, 0, 0, 32, 32, 5);
    for (r = 0; r < ROWS; r++) {
        BG_SYS_FillTileMap(list->sub, 0, (base + r) * 3 + 2, 32, 3, gOptionMenuRowPalettes[r]);
    }
    for (r = 0; r < count; r++) {
        const struct Option *o = Row(at.page, r);
        int on = highlight && list->cursor == r, value = Value(o, list->settings.ours);

        Color(list, &at.label[r], on ? 7 : 0);
        for (c = 0; c < (IsSwitch(o) ? 2 : 3); c++) {
            int chosen = IsSwitch(o) ? value == 1 - c : c == 1;

            Color(list, &at.choice[r][c], on ? (chosen ? 7 : 12) : (chosen ? 0 : 3));
            if (IsSwitch(o)) {
                Mark(list->markers[used++], choiceMarker[c], list->scrollY + 24 * r, on ? 2 + chosen : !chosen);
            }
        }
    }
    while (used < MARKERS) {
        Mark(list->markers[used++], 300, 0, 1); /* off the screen */
    }
    if (highlight) {
        BG_SYS_FillTileMap(list->sub, 0, list->cursor * 3 + 2, 32, 3, 7);
    }
    BG_SYS_MarkTileDirty(list->sub);
    ColorBar(list);
}

static void Help(const struct List *list, struct TextBox *box)
{
    const u16 *letters;

    if (list->cursor < 0 || list->cursor >= Count(at.page)) {
        BG_SYS_SetPlaneVisible(4, 0);
        return;
    }
    letters = Text(Row(at.page, list->cursor)->help);
    BG_SYS_SetPlaneVisible(4, 1);
    BMP_Clear(BMP_WIN_GetBmp(box->window), box->fill);
    if (box->stream != 0) {
        PRINTSYS_PrintStreamDelete(box->stream);
        box->stream = 0;
    }
    STRBUF_SetStringN(box->text, letters, Length(letters));
    PRINTSYS_PrintQue(box->queue, BMP_WIN_GetBmp(box->printWindow), 0, 0, box->text, box->font);
    box->printing = 1;
    box->mode = 2;
}

/* replaces: ov068 OPTION_MENU_WriteSettings */
void new_OPTION_MENU_WriteSettings(const struct Settings *s)
{
    CONFIG_SetTextSpeed(s->config, s->values[0]);
    CONFIG_SetBattleScene(s->config, s->values[1]);
    CONFIG_SetBattleStyle(s->config, s->values[2]);
    CONFIG_SetSoundMode(s->config, s->values[3]);
    CONFIG_SetButtonMode(s->config, s->values[4]);
    s->config->ours = s->ours;
    if (s == at.saved) { /* nothing is kept of what changed */
        const struct Option *o;
        u32 i;

        for (i = 0; i < OWN_MOST && (o = Own(i)) != 0; i++) {
            StoreWrite(o->store, 0, at.before[i]);
        }
    }
}

/* call: ov068 OPTION_MENU_Init OPTION_MENU_InitSettings 1 */
void new_InitSettingsAndOurs(struct Settings *settings, struct Config *config)
{
    const struct Option *o;
    u32 i;

    OPTION_MENU_InitSettings(settings, config);
    settings->ours = config->ours;
    at.saved = settings;
    for (i = 0; i < OWN_MOST && (o = Own(i)) != 0; i++) {
        at.before[i] = StoreRead(o->store, 0);
    }
}

/* replaces: ov068 OPTION_MENU_AreSettingsEqual */
int new_OPTION_MENU_AreSettingsEqual(const struct Settings *a, const struct Settings *b)
{
    const struct Option *o;
    u32 i;

    for (i = 0; i < OWN_MOST && (o = Own(i)) != 0; i++) {
        if (at.before[i] != StoreRead(o->store, 0)) {
            return 0;
        }
    }
    return a->ours == b->ours && GF_STANDARD_CompareBytes(a->values, b->values, ROWS) == 0;
}

static void Change(struct List *list, int row, int to)
{
    const struct Option *o = Row(at.page, row);

    if (to < 0 || to >= o->count || to == (int)Value(o, list->settings.ours)) {
        return;
    }
    if (o->store) {
        StoreWrite(o->store, 0, (o->least + to) ^ (o->least + o->start));
    } else {
        list->settings.ours = (list->settings.ours & ~(Mask(o) << o->bit)) | (to ^ o->start) << o->bit;
    }
    new_OPTION_MENU_WriteSettings(&list->settings);
    GFL_USE_PlaySeDefaultVolume(SE_CURSOR);
    if (!IsSwitch(o)) {
        Word(list, row);
    }
}

static void Turn(struct List *list, struct TextBox *help, int page)
{
    int i, keys = UI_GetInputMode() != 1, count;

    GFL_USE_PlaySeDefaultVolume(SE_CURSOR);
    Drop();
    for (i = 0; i < LABELS; i++) {
        void *window = OPTION_MENU_GetScreenWindow(at.screen, i);

        (page == 0 ? BMP_WIN_MakeScreen : BMP_WIN_ClearScreen)(window);
        BG_SYS_MarkTileDirty(BMP_WIN_GetBgLayer(window));
    }
    at.page = page;
    Name();
    if (page == 0) {
        OPTION_MENU_ScrollList(list, 0, -192, 192); /* the markers go back */
        OPTION_MENU_DrawList(list, keys);
        list->redraw = 1;
        ColorBar(list);
        return;
    }
    Build(list);
    count = Count(page);
    if (list->cursor >= count && list->cursor < ROWS) {
        list->cursor = count - 1;
    }
    Draw(list, keys);
    Help(list, help);
}

static void Update(struct List *list, const void *input, struct TextBox *help)
{
    int count = Count(at.page), command = OPTION_MENU_GetInputCommand(input), down = 0, c;
    struct Point touch;

    switch (command) {
    case IN_KEY:
        if (list->cursor < 0) {
            list->cursor = 0;
        } else if (list->cursor >= count && list->cursor < ROWS) {
            list->cursor = count - 1;
        }
        break;
    case IN_HOLD_UP:
    case IN_HOLD_DOWN:
        if (list->repeat++ < 10) {
            return;
        }
        /* fall through */
    case IN_UP:
    case IN_DOWN:
        list->repeat = 0;
        down = command == IN_DOWN || command == IN_HOLD_DOWN;
        if (down) {
            list->cursor = list->cursor == CANCEL ? 0 : list->cursor == count - 1 ? CONFIRM : list->cursor + 1;
        } else {
            list->cursor = list->cursor <= 0 ? CANCEL : list->cursor == CONFIRM ? count - 1 : list->cursor - 1;
        }
        GFL_USE_PlaySeDefaultVolume(SE_CURSOR);
        OPTION_MENU_RestartScreenBlink(at.screen);
        break;
    case IN_RIGHT:
    case IN_LEFT:
        down = command == IN_RIGHT ? 1 : -1;
        if (list->cursor >= 0 && list->cursor < count) {
            const struct Option *o = Row(at.page, list->cursor);

            /* on is the left one of two */
            Change(list, list->cursor, Value(o, list->settings.ours) + (IsSwitch(o) ? -down : down));
            Draw(list, 1);
            OPTION_MENU_RestartScreenBlink(at.screen);
        } else if (list->cursor == (down > 0 ? CONFIRM : CANCEL)) {
            list->cursor += down;
            GFL_USE_PlaySeDefaultVolume(SE_CURSOR);
        }
        return;
    case IN_TOUCH:
        OPTION_MENU_GetInputPoint(input, 0, &touch);
        c = touch.y - list->scrollY;
        if (c < 0 || c >= count * 24) {
            return;
        }
        list->cursor = c / 24;
        {
            const struct Option *o = Row(at.page, list->cursor);
            const u8 *from = IsSwitch(o) ? choiceTouch : stepTouch;

            for (c = 0; c < (IsSwitch(o) ? 2 : 3); c++) {
                if (touch.x >= from[c] && touch.x < from[c + 1]) {
                    Change(list, list->cursor, IsSwitch(o) ? 1 - c : (int)Value(o, list->settings.ours) + c - 1);
                }
            }
        }
        if (UI_GetInputMode() == 0) {
            UI_SetInputMode(1);
        }
        Draw(list, 0);
        OPTION_MENU_RestartScreenBlink(at.screen);
        Help(list, help);
        return;
    case IN_X:
    case IN_CONFIRM:
    case IN_CANCEL:
        Draw(list, command == IN_X);
        return;
    default:
        return;
    }
    Draw(list, 1);
    Help(list, help);
}

/* Which way a touch on the page's bar turns, or L and R. */
static int Way(const struct List *list, const void *input)
{
    u32 keys = KEY_GetTrg();
    struct Point touch;

    if (keys & (KEY_L | KEY_R)) {
        return keys & KEY_R ? 1 : -1;
    }
    if (OPTION_MENU_GetInputCommand(input) == IN_TOUCH) {
        OPTION_MENU_GetInputPoint(input, 0, &touch);
        touch.y -= list->scrollY + 24 * BAR;
        if (touch.y >= 0 && touch.y < 24) {
            return touch.x < 64 ? -1 : touch.x >= 192;
        }
    }
    return 0;
}

/* call: ov068 OPTION_MENU_StateMain OPTION_MENU_UpdateList 1 */
void new_UpdateListOrPage(struct List *list, const void *input, struct TextBox *help, void *screen, void *buttons)
{
    int way = Way(list, input), i;

    at.screen = screen;
    at.font = help->font;
    if (at.bar[1].window == 0) {
        Arrow(&at.bar[0], 2, ROW_Y(BAR), 0);
        Name();
        Arrow(&at.bar[2], 28, ROW_Y(BAR), 1);
        ColorBar(list);
    }
    for (i = 0; i < 2; i++) {
        if (at.lit[i] != 0 && --at.lit[i] == 0) {
            ColorBar(list);
        }
    }
    if (way != 0) {
        at.lit[way > 0] = 8;
        Turn(list, help, (at.page + Pages() + way) % Pages());
    } else if (at.page == 0) {
        OPTION_MENU_UpdateList(list, input, help, screen, buttons);
        return;
    } else {
        Update(list, input, help);
    }
    OPTION_MENU_IsTextDone(help);
    OPTION_MENU_ShiftInputTrail(list);
}

/* call: ov068 OPTION_MENU_ClearListHighlight OPTION_MENU_DrawList 1 */
void new_DrawListOrPage(struct List *list, int highlight)
{
    if (at.page == 0) {
        OPTION_MENU_DrawList(list, highlight);
    } else {
        Draw(list, highlight);
    }
}

/* call: ov068 OPTION_MENU_Exit OPTION_MENU_ExitList 1 */
void new_ExitListAndPages(struct List *list)
{
    int i;

    Drop();
    for (i = 0; i < 3; i++) {
        Close(&at.bar[i]);
    }
    at.page = 0;
    OPTION_MENU_ExitList(list);
}
