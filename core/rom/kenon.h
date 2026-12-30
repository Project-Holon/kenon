/* What core/src/romblock.rs hands to the code in an exported ROM. The order
 * and the sizes are repeated there (`Params`). */
#ifndef KENON_ROM_H
#define KENON_ROM_H

typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;

#define CHECK(name, is) typedef char check_##name[(is) ? 1 : -1]

#define KENON_MARK 0x4E4E454Bu
#define ANY_FORM 0xFFFFu

struct Cry {
    u16 species, form, wave;
};

struct TypeLook {
    u16 icon, label; /* files in a/0/8/3 and a/1/5/9 */
};

#define HAS_IVS 1
#define HAS_EVS 2
#define HAS_NATURE 4
#define HAS_SHINY 8
#define HAS_FRIENDSHIP 16
#define HAS_ABILITY 32
#define HAS_GIMMICKS 64

struct TrainerMon {
    u16 trainer;
    u8 slot, has;
    u8 ivs[6], evs[6]; /* HP, Attack, Defense, Sp. Atk, Sp. Def, Speed */
    u8 nature, shiny, friendship;
    u8 ability; /* 1, 2, or 3 for the hidden one */
    u32 gimmicks; /* its Tera type and so on, as a Pokemon keeps them (gimmicks.c) */
};
CHECK(trainer_mon, sizeof(struct TrainerMon) == 24);

struct TrainerSong {
    u16 trainer, song;
};

#define ANY_SEASON 4

struct WildForm {
    u16 table;
    u8 season, group, slot, form;
};
CHECK(wild_form, sizeof(struct WildForm) == 6);

/* The game's TMs and HMs. The rows of the added ones follow them. */
#define MACHINES 101

struct Machine {
    u16 item, move;
};

struct Ball {
    u16 item;
    u16 base;  /* the item of the game's ball it works like */
    u16 id;    /* what a caught Pokemon keeps */
    u16 shown; /* the id of the game's ball whose files it has */
    u32 ratio, perTurn; /* 0x1000 is 1 */
    u8 type[2];
    u8 level, turns, heals, bonus;
    short friendship; /* -1: the Pokemon's own */
    /* files, 0xFFFF for the shown ball's */
    u16 particles[6], sprite[2], icon[2];
};
CHECK(ball, sizeof(struct Ball) == 44);

struct Particles {
    u16 file, emitters, particles, spare;
    u32 size; /* of the buffer */
    u32 more; /* of the file and the records beside it */
};
CHECK(particles, sizeof(struct Particles) == 16);

struct TypeItem {
    u16 type, plate, drive, driveForm;
};

/* The settings on the pages of the Options screen, by page. Before them one
 * that only has the game's own page's title. Texts are where they start from
 * the first of these. A setting's id and bits are the same in every ROM. */
enum { OPTION_INSTANT_TEXT = 1, OPTION_MOVE_COLORS, OPTION_EFFECT_COLORS, OPTION_TRAINING, OPTION_TRANSITIONS, OPTION_BACKDROP, OPTION_SHADOWS };

struct Option {
    u8 id, page;
    u8 bit, bits; /* in the two bytes the game saves */
    u16 count, start;
    u16 title, label, help;
    u16 names; /* where its choices' texts are listed, 0 for numbers */
    int least; /* a setting of the mod's own: the first choice's value, */
    u32 store; /* and its name in the store (store.c), else 0 */
};
CHECK(option, sizeof(struct Option) == 24);

/* A mod's rules (rules.c). A rule's steps are its conditions, then its
 * actions. */
struct Rule {
    u16 event, first, count, spare;
};

struct Step {
    u8 op;
    u8 to;    /* what it writes, TO_... */
    u8 size;  /* of an event's field */
    u8 state; /* STATE_... */
    u16 value, sub; /* rows of ruleNodes, or NO_NODE */
    u32 at;   /* the field's place, or the name in the store */
};
CHECK(step, sizeof(struct Step) == 12);

struct Node {
    u8 op, more;
    u16 left;
    int value;
};
CHECK(node, sizeof(struct Node) == 8);

struct RuleTable {
    u32 first, count; /* rows of ruleValues, by key */
    int other;        /* for a key that is not there */
};

struct RuleValue {
    int key, value;
};

/* A setting of the mod itself. */
struct RuleSetting {
    u32 name;
    int start;
};

/* A place on the map as a battle has it. */
struct CameraShift {
    int pull; /* the part of the way to what it looks at */
    int turn, lift, side, tilt, aim; /* angles: 0x10000 all round */
};
struct RealMap {
    int rise, back; /* the foe's side from where the game has it */
    struct CameraShift far, rest; /* the opening's camera, the others */
    /* the trainers, moved right, up and back: the foe's, yours, your partner's */
    int trainers[3][3];
    int sizes[3];
    int partner; /* your partner's trainer stands at slot 12 */
    int sun; /* how the map lies to the sun, 0x10000 all round; -1: indoors */
    u32 ground[4]; /* what each slot stands in by season, 4 bits a slot (sunk.c) */
};
CHECK(real_map, sizeof(struct RealMap) == 128);

struct Kenon {
    u32 mark;
    u32 lastSpecies, lastItem, lastMove;
    /* the script in a/0/6/6 that each move plays */
    const u16 *anims;
    u32 animCount;
    const struct Cry *cries;
    u32 cryCount;
    /* 0 without new types: the parts for them are left out then */
    u32 typeCount;
    /* by attacking type, a row of typeCount */
    const u8 *typeChart;
    const struct TypeLook *typeLooks;
    u32 fairyType; /* 0 for none */
    const struct TrainerMon *trainerMons;
    u32 trainerMonCount;
    const struct TrainerSong *trainerSongs;
    u32 trainerSongCount;
    const struct WildForm *wildForms;
    u32 wildFormCount;
    const struct Machine *machines;
    u32 machineCount;
    const struct Ball *balls;
    u32 ballCount;
    const struct Particles *particles;
    u32 particleCount;
    const struct TypeItem *typeItems;
    u32 typeItemCount;
    const struct Option *options;
    u32 optionCount;
    const u16 *typeColors; /* for the names of moves */
    u32 typeColorCount;
    const u16 *tints; /* for particles */
    u32 tintCount;
    const u8 *sheets; /* a sprite has more than one (sheets.c) */
    u32 sheetCount;
    const u8 *moreActors; /* a script has more than four (clacts.c) */
    u32 moreActorsCount;
    const u32 *realMaps; /* battles stand on the map: the list of zones, a file of a/0/1/1 (realmap.c) */
    u32 realMapCount;
    const struct Rule *rules;
    u32 ruleCount;
    const struct Step *ruleSteps;
    u32 ruleStepCount;
    const struct Node *ruleNodes;
    u32 ruleNodeCount;
    const struct RuleTable *ruleTables;
    u32 ruleTableCount;
    const struct RuleValue *ruleValues;
    u32 ruleValueCount;
    const struct RuleSetting *ruleSettings;
    u32 ruleSettingCount;
    const u16 *ruleTexts; /* one after the other, each with its end */
    u32 ruleTextUnits;
    u32 keepsStore; /* the save has room for store.c */
};
CHECK(kenon, sizeof(struct Kenon) == 212);

extern const struct Kenon kenon;

u32 OptionValue(u32 id);
int SameFrame(int result, int moved);

/* The move whose animation played last. */
extern u32 shownMove;

#endif
