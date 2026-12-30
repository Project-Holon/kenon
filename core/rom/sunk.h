#define SUNK_SLOTS 8

/* How many of its texels (20.12) the Pokemon at a slot stands in its ground
 * (struct RealMap): work is its McssWork. */
struct Body;
int SunkTexels(struct Body *body, u32 species, u32 form, int doll, u32 clock);
void SunkForget(void);
