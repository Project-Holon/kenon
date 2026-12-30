/*
 * The words eidos's battle_handlers.c reads and the lines its own effects
 * say, as core/src/rom_effects.json. tools/rom-code.py runs it.
 */
#include <stdio.h>

#include "battle_handlers.c"

int bw_type_by_name(const char *s, size_t n) { return -1; }
u32 bw_type_count(void) { return 17; }
#define UNUSED(result, name, ...) result name(__VA_ARGS__) { return 0; }
UNUSED(int, bw_mod_text_get, u32 a, u32 b, u32 c, u32 d, u16 *e, u32 f)
UNUSED(int, bw_mod_text_set_for, const char *r, u32 a, u32 b, u32 c, u32 d, const u16 *u, u32 n)
UNUSED(u32, bw_mod_text_language, void)
UNUSED(u32, WAZA_TOOL_GetParam, u32 a, u32 b)
UNUSED(u32, bw_mod_count, void)
UNUSED(const char *, bw_mod_root_at, u32 i)
void bw_move_kinds_load(void) {}

static void words(const char *key, const Word *w)
{
    printf("  \"%s\": {", key);
    for (int i = 0; w[i].name; i++) {
        printf("%s\"%s\": %d", i ? ", " : "", w[i].name, w[i].value);
    }
    printf("}");
}

static void names(const char *key, const char *const *list, int n, int first)
{
    printf(" \"%s\": {", key);
    for (int i = 0; i < n; i++) {
        printf("%s\"%s\": %d", i ? ", " : "", list[i], first + i);
    }
    printf("},\n");
}

int main(void)
{
    printf("{\n");
    names("moves", k_named, BW_BH_NAMED_END - BW_BH_NAMED_FIRST, BW_BH_NAMED_FIRST);
    names("abilities", k_named_abilities, BW_BH_ABILITY_NAMED_END - BW_BH_ABILITY_NAMED_FIRST, BW_BH_ABILITY_NAMED_FIRST);
    names("keys", k_keys, BW_BH_KEY_COUNT, 0);
    printf(" \"points\": {");
    for (size_t i = 0; i < sizeof k_points / sizeof k_points[0]; i++) {
        printf("%s\"%s\": %d", i ? ", " : "", k_points[i].name, k_points[i].id);
    }
    printf("},\n");
    printf(" \"words\": {\n");
    const struct { const char *key; const Word *words; } all[] = {
        { "stat", k_stats }, { "status", k_status }, { "weather", k_weather }, { "kind", k_kinds },
        { "terrain", k_terrain }, { "while", k_while }
    };
    for (int i = 0; i < 6; i++) {
        words(all[i].key, all[i].words);
        printf(i < 5 ? ",\n" : "\n },\n");
    }
    printf(" \"plain\": [%d, %d],\n \"lines\": [\n", BW_BH_LINE_ELECTRIC_BLOCK_PLAIN, BW_BH_LINE_PSYCHIC_BLOCK_PLAIN + 3);
    for (int i = 0; i < NAMED_LINE_COUNT; i++) {
        const NamedLine *l = &k_named_lines[i];

        printf("  {\"base\": %d, \"bank\": %u, \"line\": %u, \"text\": [", l->base, l->bank, l->line);
        for (int k = 0; k < 5; k++) {
            printf(k ? ", " : "");
            if (l->text[k] == NULL) {
                printf("null");
                continue;
            }
            printf("\"");
            for (const char *c = l->text[k]; *c; c++) {
                printf(*c == '\n' ? "|" : *c == '"' ? "\\\"" : "%c", *c);
            }
            printf("\"");
        }
        printf("]}%s\n", i + 1 < NAMED_LINE_COUNT ? "," : "");
    }
    printf(" ]\n}\n");
    return 0;
}
