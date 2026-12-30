/* Written by tools/rom-events.py from eidos's tables. */
#ifndef EVENTS_H
#define EVENTS_H

#include "kenon.h"

typedef signed char s8;
typedef signed short s16;
typedef signed int s32;

struct MonRef {
    u32 handle; /* 0: found by the place */
    u8 place, side, box, slot;
};
enum { MON_PARTY, MON_BOX, MON_BATTLE, MON_WILD };

struct EventHead {
    u32 size, kind;
};

#define EVENT_game_new 1
struct Event_game_new {
    struct EventHead head;
};
CHECK(event_game_new, sizeof(struct Event_game_new) == 8);

#define EVENT_save_begin 2
struct Event_save_begin {
    struct EventHead head;
    u32 play_seconds;
    u16 zone;
};
CHECK(event_save_begin, sizeof(struct Event_save_begin) == 16);

#define EVENT_save_done 3
struct Event_save_done {
    struct EventHead head;
    u32 play_seconds;
    u16 zone;
    u8 ok;
};
CHECK(event_save_done, sizeof(struct Event_save_done) == 16);

#define EVENT_save_load 4
struct Event_save_load {
    struct EventHead head;
    u32 play_seconds;
    u16 zone;
    u8 state_in_step;
};
CHECK(event_save_load, sizeof(struct Event_save_load) == 16);

#define EVENT_game_cleared 5
struct Event_game_cleared {
    struct EventHead head;
    u32 play_seconds;
    u8 team_count;
    struct MonRef team[6];
};
CHECK(event_game_cleared, sizeof(struct Event_game_cleared) == 64);

#define EVENT_route_change 10
struct Event_route_change {
    struct EventHead head;
    u16 zone;
    u16 prev_zone;
    u8 season;
    u8 how;
};
CHECK(event_route_change, sizeof(struct Event_route_change) == 16);

#define EVENT_map_warp 11
struct Event_map_warp {
    struct EventHead head;
    u16 zone;
    u16 dest_zone;
    s16 dest_x;
    s16 dest_z;
};
CHECK(event_map_warp, sizeof(struct Event_map_warp) == 16);

#define EVENT_player_step 12
struct Event_player_step {
    struct EventHead head;
    u16 zone;
    s16 x;
    s16 y;
    s16 z;
    u8 dir;
    u8 mode;
};
CHECK(event_player_step, sizeof(struct Event_player_step) == 20);

#define EVENT_trainer_spotted 13
struct Event_trainer_spotted {
    struct EventHead head;
    u16 trainer_id;
    u16 partner_id;
    u8 distance;
};
CHECK(event_trainer_spotted, sizeof(struct Event_trainer_spotted) == 16);

#define EVENT_npc_talk 14
struct Event_npc_talk {
    struct EventHead head;
    u16 zone;
    u16 object_id;
    u16 script_id;
};
CHECK(event_npc_talk, sizeof(struct Event_npc_talk) == 16);

#define EVENT_menu_open 15
struct Event_menu_open {
    struct EventHead head;
};
CHECK(event_menu_open, sizeof(struct Event_menu_open) == 8);

#define EVENT_menu_build 16
struct Event_menu_build {
    struct EventHead head;
    u32 entries;
};
CHECK(event_menu_build, sizeof(struct Event_menu_build) == 12);

#define EVENT_field_move 17
struct Event_field_move {
    struct EventHead head;
    u16 move;
    struct MonRef user;
};
CHECK(event_field_move, sizeof(struct Event_field_move) == 20);

#define EVENT_pc_open 18
struct Event_pc_open {
    struct EventHead head;
};
CHECK(event_pc_open, sizeof(struct Event_pc_open) == 8);

#define EVENT_encounter_wild 30
struct Event_encounter_wild {
    struct EventHead head;
    u16 zone;
    u8 method;
    u8 slot;
    u16 species;
    u8 level;
    u8 shiny;
    u8 double_;
    u8 reroll;
    u8 level2;
    u16 species2;
};
CHECK(event_encounter_wild, sizeof(struct Event_encounter_wild) == 24);

#define EVENT_encounter_static 31
struct Event_encounter_static {
    struct EventHead head;
    u16 zone;
    u16 species;
    u8 level;
    u8 kind;
    u16 music;
};
CHECK(event_encounter_static, sizeof(struct Event_encounter_static) == 16);

#define EVENT_encounter_trainer 32
struct Event_encounter_trainer {
    struct EventHead head;
    u16 trainer_id;
    u16 partner_id;
    u8 format;
    u16 music;
};
CHECK(event_encounter_trainer, sizeof(struct Event_encounter_trainer) == 16);

#define EVENT_mon_create 40
struct Event_mon_create {
    struct EventHead head;
    u16 species;
    u8 level;
    u8 shiny;
    u8 nature;
    u32 personality;
    u8 shiny_mode;
    u16 shiny_odds;
};
CHECK(event_mon_create, sizeof(struct Event_mon_create) == 24);

#define EVENT_mon_receive 41
struct Event_mon_receive {
    struct EventHead head;
    struct MonRef mon;
    u8 source;
    u8 to_box;
    u16 species;
    u8 level;
    u8 shiny;
    u16 zone;
};
CHECK(event_mon_receive, sizeof(struct Event_mon_receive) == 24);

#define EVENT_mon_nickname 42
struct Event_mon_nickname {
    struct EventHead head;
    struct MonRef mon;
    u8 force;
};
CHECK(event_mon_nickname, sizeof(struct Event_mon_nickname) == 20);

#define EVENT_mon_evolve 43
struct Event_mon_evolve {
    struct EventHead head;
    struct MonRef mon;
    u16 from;
    u16 to;
    u8 method;
};
CHECK(event_mon_evolve, sizeof(struct Event_mon_evolve) == 24);

#define EVENT_mon_exp 44
struct Event_mon_exp {
    struct EventHead head;
    struct MonRef mon;
    u32 amount;
    u32 exp;
    u8 level;
    u8 source;
    u8 wild;
};
CHECK(event_mon_exp, sizeof(struct Event_mon_exp) == 28);

#define EVENT_mon_levelup 45
struct Event_mon_levelup {
    struct EventHead head;
    struct MonRef mon;
    u8 from;
    u8 to;
    u8 source;
    u16 item;
};
CHECK(event_mon_levelup, sizeof(struct Event_mon_levelup) == 24);

#define EVENT_move_learn 46
struct Event_move_learn {
    struct EventHead head;
    struct MonRef mon;
    u16 move;
    u8 source;
    u8 slot;
    u16 replaced;
};
CHECK(event_move_learn, sizeof(struct Event_move_learn) == 24);

#define EVENT_mon_release 47
struct Event_mon_release {
    struct EventHead head;
    struct MonRef mon;
    u16 species;
};
CHECK(event_mon_release, sizeof(struct Event_mon_release) == 20);

#define EVENT_box_deposit 48
struct Event_box_deposit {
    struct EventHead head;
    struct MonRef mon;
    u8 box;
    u8 slot;
};
CHECK(event_box_deposit, sizeof(struct Event_box_deposit) == 20);

#define EVENT_box_withdraw 49
struct Event_box_withdraw {
    struct EventHead head;
    struct MonRef mon;
    u8 box;
    u8 slot;
};
CHECK(event_box_withdraw, sizeof(struct Event_box_withdraw) == 20);

#define EVENT_party_swap 50
struct Event_party_swap {
    struct EventHead head;
    u8 slot_a;
    u8 slot_b;
};
CHECK(event_party_swap, sizeof(struct Event_party_swap) == 12);

#define EVENT_mon_helditem 51
struct Event_mon_helditem {
    struct EventHead head;
    struct MonRef mon;
    u16 item;
    u16 previous;
};
CHECK(event_mon_helditem, sizeof(struct Event_mon_helditem) == 20);

#define EVENT_egg_hatch 52
struct Event_egg_hatch {
    struct EventHead head;
    struct MonRef mon;
    u16 species;
};
CHECK(event_egg_hatch, sizeof(struct Event_egg_hatch) == 20);

#define EVENT_trade_ingame 53
struct Event_trade_ingame {
    struct EventHead head;
    u16 trade_id;
    struct MonRef given;
    u16 received_species;
};
CHECK(event_trade_ingame, sizeof(struct Event_trade_ingame) == 24);

#define EVENT_mon_cure 54
struct Event_mon_cure {
    struct EventHead head;
    struct MonRef mon;
    u8 status;
    u8 source;
    u16 item;
};
CHECK(event_mon_cure, sizeof(struct Event_mon_cure) == 20);

#define EVENT_mon_pp 55
struct Event_mon_pp {
    struct EventHead head;
    struct MonRef mon;
    u8 slot;
    u8 source;
    u16 move;
    u16 amount;
};
CHECK(event_mon_pp, sizeof(struct Event_mon_pp) == 24);

#define EVENT_mon_form 56
struct Event_mon_form {
    struct EventHead head;
    struct MonRef mon;
    u16 species;
    u8 from;
    u8 to;
    u8 source;
};
CHECK(event_mon_form, sizeof(struct Event_mon_form) == 24);

#define EVENT_battle_start 70
struct Event_battle_start {
    struct EventHead head;
    u8 wild;
    u8 format;
    u16 trainer_id[2];
    s8 level_adjust;
    u32 opponent_party;
};
CHECK(event_battle_start, sizeof(struct Event_battle_start) == 20);

#define EVENT_battle_action 71
struct Event_battle_action {
    struct EventHead head;
    struct MonRef mon;
    u8 side;
    u8 action;
    u16 move;
    u8 switch_to;
};
CHECK(event_battle_action, sizeof(struct Event_battle_action) == 24);

#define EVENT_battle_item 72
struct Event_battle_item {
    struct EventHead head;
    u16 item;
    struct MonRef mon;
    u8 ball;
    u8 revive;
};
CHECK(event_battle_item, sizeof(struct Event_battle_item) == 24);

#define EVENT_battle_switch 73
struct Event_battle_switch {
    struct EventHead head;
    struct MonRef out;
    struct MonRef in;
    u8 forced;
};
CHECK(event_battle_switch, sizeof(struct Event_battle_switch) == 28);

#define EVENT_battle_escape 74
struct Event_battle_escape {
    struct EventHead head;
    struct MonRef mon;
};
CHECK(event_battle_escape, sizeof(struct Event_battle_escape) == 16);

#define EVENT_battle_move 75
struct Event_battle_move {
    struct EventHead head;
    struct MonRef user;
    u16 move;
    struct MonRef target;
    u16 turn;
};
CHECK(event_battle_move, sizeof(struct Event_battle_move) == 32);

#define EVENT_battle_damage 76
struct Event_battle_damage {
    struct EventHead head;
    struct MonRef attacker;
    struct MonRef target;
    u16 move;
    u32 amount;
    u16 target_hp;
    u16 target_max_hp;
    u8 critical;
    u8 effectiveness;
};
CHECK(event_battle_damage, sizeof(struct Event_battle_damage) == 40);

#define EVENT_battle_faint 77
struct Event_battle_faint {
    struct EventHead head;
    struct MonRef mon;
    u8 side;
    struct MonRef cause;
    u16 cause_move;
    u32 cause_damage;
    u16 turn;
};
CHECK(event_battle_faint, sizeof(struct Event_battle_faint) == 40);

#define EVENT_catch_attempt 78
struct Event_catch_attempt {
    struct EventHead head;
    struct MonRef target;
    u16 species;
    u8 level;
    u8 shiny;
    u16 ball;
    u8 rate;
    u8 static_;
};
CHECK(event_catch_attempt, sizeof(struct Event_catch_attempt) == 24);

#define EVENT_catch_result 79
struct Event_catch_result {
    struct EventHead head;
    struct MonRef target;
    u16 species;
    u16 ball;
    u8 caught;
    u8 shakes;
};
CHECK(event_catch_result, sizeof(struct Event_catch_result) == 24);

#define EVENT_battle_end 80
struct Event_battle_end {
    struct EventHead head;
    u8 outcome;
    u8 wild;
    u16 trainer_id[2];
    u16 turns;
};
CHECK(event_battle_end, sizeof(struct Event_battle_end) == 16);

#define EVENT_whiteout 81
struct Event_whiteout {
    struct EventHead head;
    u8 in_battle;
    u32 money_lost;
};
CHECK(event_whiteout, sizeof(struct Event_whiteout) == 16);

#define EVENT_battle_trainer_mon 82
struct Event_battle_trainer_mon {
    struct EventHead head;
    u16 trainer_id;
    u8 index;
    u8 level;
    u16 species;
    u16 item;
    u16 move1;
    u16 move2;
    u16 move3;
    u16 move4;
    u16 ability;
    u8 form;
};
CHECK(event_battle_trainer_mon, sizeof(struct Event_battle_trainer_mon) == 28);

#define EVENT_battle_exp 83
struct Event_battle_exp {
    struct EventHead head;
    u8 members;
    u8 wild;
    u16 scale;
    u32 total;
    u8 share;
    u8 share_pad[3];
};
CHECK(event_battle_exp, sizeof(struct Event_battle_exp) == 20);

#define EVENT_battle_ai 84
struct Event_battle_ai {
    struct EventHead head;
    struct MonRef mon;
    struct MonRef target;
    u8 stage;
    u8 switch_to;
    u8 move;
    u8 target_pos;
    u16 item;
    u16 pad;
    s32 scores[4];
};
CHECK(event_battle_ai, sizeof(struct Event_battle_ai) == 48);

#define EVENT_battle_ai_replace 85
struct Event_battle_ai_replace {
    struct EventHead head;
    struct MonRef foe;
    u8 count;
    u8 order[6];
    u8 pad;
};
CHECK(event_battle_ai_replace, sizeof(struct Event_battle_ai_replace) == 24);

#define EVENT_battle_ability 86
struct Event_battle_ability {
    struct EventHead head;
    struct MonRef mon;
    u16 ability;
    u8 side;
    u8 pad;
};
CHECK(event_battle_ability, sizeof(struct Event_battle_ability) == 20);

#define EVENT_battle_stat 87
struct Event_battle_stat {
    struct EventHead head;
    struct MonRef mon;
    u8 stat;
    s8 delta;
    u8 side;
    u8 pad;
};
CHECK(event_battle_stat, sizeof(struct Event_battle_stat) == 20);

#define EVENT_battle_held_item 88
struct Event_battle_held_item {
    struct EventHead head;
    struct MonRef mon;
    u16 item;
    u8 side;
    u8 pad;
};
CHECK(event_battle_held_item, sizeof(struct Event_battle_held_item) == 20);

#define EVENT_battle_status 89
struct Event_battle_status {
    struct EventHead head;
    struct MonRef mon;
    struct MonRef source;
    u16 status;
    u8 applied;
    u8 side;
};
CHECK(event_battle_status, sizeof(struct Event_battle_status) == 28);

#define EVENT_item_add 90
struct Event_item_add {
    struct EventHead head;
    u16 item;
    u16 count;
    u8 pocket;
    u8 source;
};
CHECK(event_item_add, sizeof(struct Event_item_add) == 16);

#define EVENT_item_use 91
struct Event_item_use {
    struct EventHead head;
    u16 item;
    struct MonRef target;
};
CHECK(event_item_use, sizeof(struct Event_item_use) == 20);

#define EVENT_shop_buy 92
struct Event_shop_buy {
    struct EventHead head;
    u16 item;
    u32 price;
};
CHECK(event_shop_buy, sizeof(struct Event_shop_buy) == 16);

#define EVENT_money_change 93
struct Event_money_change {
    struct EventHead head;
    s32 delta;
    u32 before;
    u8 source;
};
CHECK(event_money_change, sizeof(struct Event_money_change) == 20);

#define EVENT_heal 94
struct Event_heal {
    struct EventHead head;
    u8 source;
    u8 mask;
    u16 script_id;
};
CHECK(event_heal, sizeof(struct Event_heal) == 12);

#define EVENT_heal_hp 95
struct Event_heal_hp {
    struct EventHead head;
    struct MonRef mon;
    u16 hp;
    u16 max_hp;
    u16 amount;
    u8 source;
};
CHECK(event_heal_hp, sizeof(struct Event_heal_hp) == 24);

#define EVENT_mon_revive 96
struct Event_mon_revive {
    struct EventHead head;
    struct MonRef mon;
    u16 hp;
    u16 max_hp;
    u16 item;
    u16 move;
    u8 source;
};
CHECK(event_mon_revive, sizeof(struct Event_mon_revive) == 28);

#define EVENT_badge_get 110
struct Event_badge_get {
    struct EventHead head;
    u8 badge;
    u8 count;
};
CHECK(event_badge_get, sizeof(struct Event_badge_get) == 12);

#define EVENT_flag_set 111
struct Event_flag_set {
    struct EventHead head;
    u16 flag;
    u8 value;
};
CHECK(event_flag_set, sizeof(struct Event_flag_set) == 12);

#define EVENT_dex_register 112
struct Event_dex_register {
    struct EventHead head;
    u16 species;
    u8 caught;
};
CHECK(event_dex_register, sizeof(struct Event_dex_register) == 12);

#define EVENT_battle_turn 113
struct Event_battle_turn {
    struct EventHead head;
    u16 turn;
    u8 weather;
    u8 pad;
};
CHECK(event_battle_turn, sizeof(struct Event_battle_turn) == 12);

#define EVENT_script_done 114
struct Event_script_done {
    struct EventHead head;
    u32 ticket;
    u16 script_id;
    u16 pad;
};
CHECK(event_script_done, sizeof(struct Event_script_done) == 16);

#define EVENT_move_forget 115
struct Event_move_forget {
    struct EventHead head;
    u16 species;
    u16 move;
    u8 allowed;
    u8 pad[3];
};
CHECK(event_move_forget, sizeof(struct Event_move_forget) == 16);

#define EVENT_mon_shiny 116
struct Event_mon_shiny {
    struct EventHead head;
    u32 ot_id;
    u32 personality;
    u32 value;
    u32 threshold;
};
CHECK(event_mon_shiny, sizeof(struct Event_mon_shiny) == 24);

#define EVENT_item_usable 117
struct Event_item_usable {
    struct EventHead head;
    u16 item;
    u8 slot;
    u8 usable;
};
CHECK(event_item_usable, sizeof(struct Event_item_usable) == 12);

#define EVENT_season_change 118
struct Event_season_change {
    struct EventHead head;
    u8 clock_season;
    u8 season;
    u16 pad;
};
CHECK(event_season_change, sizeof(struct Event_season_change) == 12);

#define EVENT_encounter_slot 119
struct Event_encounter_slot {
    struct EventHead head;
    u8 method;
    u8 roll;
    u8 slot;
    u8 slot_count;
};
CHECK(event_encounter_slot, sizeof(struct Event_encounter_slot) == 12);

#define EVENT_battle_type_effect 120
struct Event_battle_type_effect {
    struct EventHead head;
    u8 atk_type;
    u8 def_type;
    u8 effect;
    u8 pad;
};
CHECK(event_battle_type_effect, sizeof(struct Event_battle_type_effect) == 12);

#define EVENT_starter_choices 121
struct Event_starter_choices {
    struct EventHead head;
    u16 species[3];
    u16 pad;
};
CHECK(event_starter_choices, sizeof(struct Event_starter_choices) == 16);

#define EVENT_egg_species 122
struct Event_egg_species {
    struct EventHead head;
    u16 mother;
    u16 father;
    u16 species;
    u16 pad;
    u32 rules;
};
CHECK(event_egg_species, sizeof(struct Event_egg_species) == 20);

#define EVENT_text_input_done 123
struct Event_text_input_done {
    struct EventHead head;
    u32 ticket;
    u16 count;
    u8 cancelled;
    u8 pad;
    u16 units[48];
};
CHECK(event_text_input_done, sizeof(struct Event_text_input_done) == 112);

#define EVENT_world 124
struct Event_world {
    struct EventHead head;
    u32 kind;
    u32 size;
    u32 ticket;
    u32 player;
};
CHECK(event_world, sizeof(struct Event_world) == 24);

#define EVENT_ap 125
struct Event_ap {
    struct EventHead head;
    u32 kind;
    u32 size;
    u32 ticket;
    u32 pad;
};
CHECK(event_ap, sizeof(struct Event_ap) == 24);

#define EVENT_move_known 126
struct Event_move_known {
    struct EventHead head;
    u8 slot;
    u8 site;
    u16 species;
    u16 move;
    u8 known;
    u8 pad;
};
CHECK(event_move_known, sizeof(struct Event_move_known) == 16);

#define EVENT_web 127
struct Event_web {
    struct EventHead head;
    u32 ticket;
    s32 status;
    u32 size;
    u32 pad;
};
CHECK(event_web, sizeof(struct Event_web) == 24);

#define EVENT_setting_button 128
struct Event_setting_button {
    struct EventHead head;
    u8 key[64];
};
CHECK(event_setting_button, sizeof(struct Event_setting_button) == 72);

#define EVENT_confirm_done 129
struct Event_confirm_done {
    struct EventHead head;
    u32 ticket;
    u32 tag;
    u8 answer;
    u8 pad[3];
};
CHECK(event_confirm_done, sizeof(struct Event_confirm_done) == 20);

#define EVENT_trade_link 130
struct Event_trade_link {
    struct EventHead head;
    struct MonRef given;
    u16 given_species;
    u16 received_species;
    u8 received_level;
    u8 received_form;
    u8 partner;
    u8 pad;
    u32 received_personality;
    u32 received_trainer_id;
};
CHECK(event_trade_link, sizeof(struct Event_trade_link) == 32);

#define EVENT_battle_link 131
struct Event_battle_link {
    struct EventHead head;
    u8 kind;
    u8 partner;
    u8 pad[2];
};
CHECK(event_battle_link, sizeof(struct Event_battle_link) == 12);

#define EVENT_battle_gimmick 132
struct Event_battle_gimmick {
    struct EventHead head;
    struct MonRef mon;
    u16 kind;
    u16 species;
    u16 value;
    u8 side;
    u8 pad;
};
CHECK(event_battle_gimmick, sizeof(struct Event_battle_gimmick) == 24);

#define EVENT_battle_gimmick_end 133
struct Event_battle_gimmick_end {
    struct EventHead head;
    struct MonRef mon;
    u16 kind;
    u16 species;
    u16 value;
    u8 side;
    u8 pad;
};
CHECK(event_battle_gimmick_end, sizeof(struct Event_battle_gimmick_end) == 24);

#define EVENT_battle_code 134
struct Event_battle_code {
    struct EventHead head;
    struct MonRef mon;
    u16 point;
    u16 id;
    u8 kind;
    u8 owner;
    u8 side;
    u8 pad;
};
CHECK(event_battle_code, sizeof(struct Event_battle_code) == 24);

/* the values a rule reads and writes, `state` in rules.json */
enum {
    STATE_money,
    STATE_badges,
    STATE_badge,
    STATE_zone,
    STATE_player_x,
    STATE_player_z,
    STATE_party_count,
    STATE_species,
    STATE_level,
    STATE_hp,
    STATE_max_hp,
    STATE_type1,
    STATE_type2,
    STATE_shiny,
    STATE_held_item,
    STATE_species_type1,
    STATE_species_type2,
    STATE_species_bst,
    STATE_caught,
    STATE_item_count,
    STATE_work,
    STATE_personality,
    STATE_ot_id,
    STATE_exp,
    STATE_friendship,
    STATE_ability,
    STATE_move1,
    STATE_move2,
    STATE_move3,
    STATE_move4,
    STATE_is_egg,
    STATE_gender,
    STATE_form,
    STATE_nature,
    STATE_has_nickname,
    STATE_fateful,
    STATE_origin_game,
    STATE_met_location,
    STATE_ball,
    STATE_met_level,
    STATE_place,
    STATE_side,
    STATE_species_stage,
    STATE_gender_ratio,
    STATE_egg_group1,
    STATE_egg_group2,
    STATE_growth,
    STATE_catch_rate,
    STATE_species_base,
    STATE_area,
    STATE_area_of,
    STATE_wild_battle,
    STATE_battle_trainer,
    STATE_battle_trainer2,
    STATE_play_seconds,
    STATE_owned,
    STATE_party_max_level,
    STATE_party_alive,
    STATE_party_has_type,
    STATE_item_pocket,
    STATE_move_type,
    STATE_move_power,
    STATE_move_class,
    STATE_battle_style,
    STATE_national_dex,
    STATE_in_battle,
    STATE_tera_type,
    STATE_dynamax_level,
    STATE_gigantamax,
    STATE_battle_value,
    STATE_battle_ratio,
    STATE_battle_work,
    STATE_battle_terrain,
    STATE_battle_terrain_turns,
    STATE_battle_weather,
    STATE_battle_weather_turns,
    STATE_battle_grounded,
    STATES
};

#endif
