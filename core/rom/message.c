/*
 * part: rules
 * The texts a mod's rules show. One waits here until a window can take it:
 * the battle's (message_battle.c) or the field's (quiet.c). Each text is in
 * kenon.ruleTexts, with 0xE001 to 0xE009 where its values go. A question is a
 * text with a choice after it.
 */
#include "rules.h"

#define QUEUE 8
#define VALUES 9
#define PLACE 0xE000u
#define END 0xFFFFu
#define BREAK 0xFFFEu
#define RAW 160

struct GfFont;

extern u32 GF_FONT_GetCharWidth(struct GfFont *font, u16 character);

static struct {
    u32 text;
    u32 after; /* The game works a turn out before it shows any of it: the text goes behind these steps. */
    s32 values[VALUES];
    u32 ticket, tag; /* of a question: a text has the ticket 0 */
} queue[QUEUE];
static u32 waiting;
/* The question on the screen. */
static u32 tickets, asked, askedTag;
static u8 answering;

static void Add(u32 text, const s32 *values, u32 ticket, u32 tag)
{
    u32 after = battle.main != 0 && battle.steps != 0 && !answering ? *battle.steps : 0;
    u32 at, i;

    if (waiting == QUEUE) {
        return;
    }
    if (answering) {
        /* What an answer brings comes before the steps not shown yet. */
        for (at = 0; at < waiting && queue[at].after == 0; at++) {
        }
        for (i = waiting; i > at; i--) {
            queue[i] = queue[i - 1];
        }
    } else {
        at = waiting;
        for (i = 0; i < waiting; i++) {
            if (queue[i].after > after) {
                queue[i].after = 0; /* the turn before */
            }
        }
    }
    queue[at].text = text;
    queue[at].after = after;
    queue[at].ticket = ticket;
    queue[at].tag = tag;
    for (i = 0; i < VALUES; i++) {
        queue[at].values[i] = values[i];
    }
    waiting++;
}

void MessageAdd(u32 text, const s32 *values)
{
    Add(text, values, 0, 0);
}

u32 MessageAsk(u32 text, const s32 *values, u32 tag)
{
    Add(text, values, ++tickets, tag);
    return tickets;
}

int MessageAsks(void)
{
    return waiting != 0 && queue[0].ticket != 0;
}

int MessageAsked(void)
{
    return asked != 0;
}

void MessageAnswer(int yes)
{
    struct Event_confirm_done e = {{0}};

    e.ticket = asked;
    e.tag = askedTag;
    e.answer = yes;
    asked = 0;
    answering = 1;
    Fire(EVENT_confirm_done, &e, sizeof e);
    answering = 0;
}

int MessageWaits(u32 step)
{
    return waiting != 0 && step > queue[0].after;
}

static u32 Number(u16 *out, u32 at, s32 value)
{
    u16 digits[10];
    u32 n = 0, left = value < 0 ? 0u - (u32)value : (u32)value;

    if (value < 0 && at < RAW) {
        out[at++] = '-';
    }
    do {
        digits[n++] = '0' + left % 10;
        left /= 10;
    } while (left != 0);
    while (n != 0 && at < RAW) {
        out[at++] = digits[--n];
    }
    return at;
}

/* The second line follows a break. From the third on the window waits for the
 * player and scrolls. */
static u32 Break(u16 *out, u32 at, u32 line)
{
    if (line > 1 && at + 4 < MESSAGE) {
        out[at++] = 0xF000;
        out[at++] = 0xBE00;
        out[at++] = 0;
    }
    if (at + 1 < MESSAGE) {
        out[at++] = BREAK;
    }
    return at;
}

/* The first text that waits, in lines that fit `width`: out has room for MESSAGE. */
void MessageTake(struct GfFont *font, u32 width, u16 *out)
{
    const u16 *from = kenon.ruleTexts + queue[0].text;
    u16 raw[RAW];
    u32 count = 0, at = 0, line = 0, used = 0, i, j, k;

    for (; *from != END && count < RAW; from++) {
        if (*from > PLACE && *from <= PLACE + VALUES) {
            count = Number(raw, count, queue[0].values[*from - PLACE - 1]);
        } else {
            raw[count++] = *from;
        }
    }
    asked = queue[0].ticket;
    askedTag = queue[0].tag;
    waiting--;
    for (i = 0; i < waiting; i++) {
        queue[i] = queue[i + 1];
    }
    for (i = 0; i < count; i = j) {
        u32 word = 0;

        for (j = i; j < count && raw[j] != ' ' && raw[j] != BREAK; j++) {
            word += GF_FONT_GetCharWidth(font, raw[j]) + 1;
        }
        if (j == i) {
            j++;
            if (raw[i] == BREAK) {
                at = Break(out, at, ++line);
                used = 0;
            } else if (used != 0 && at + 1 < MESSAGE) {
                out[at++] = ' ';
                used += GF_FONT_GetCharWidth(font, ' ') + 1;
            }
            continue;
        }
        if (used != 0 && used + word > width) {
            at -= out[at - 1] == ' ';
            at = Break(out, at, ++line);
            used = 0;
        }
        for (k = i; k < j; k++) {
            u32 wide = GF_FONT_GetCharWidth(font, raw[k]) + 1;

            if (used != 0 && used + wide > width) {
                at = Break(out, at, ++line);
                used = 0;
            }
            if (at + 1 < MESSAGE) {
                out[at++] = raw[k];
                used += wide;
            }
        }
    }
    out[at] = END;
}
