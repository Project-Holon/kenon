/*
 * The start of the block. core/src/romblock.rs fills in the rest, so no file
 * that reads it may see this definition: the compiler would take the zeros
 * for the values.
 */
#include "kenon.h"

const struct Kenon kenon = { KENON_MARK };

extern void MI_CpuFill8(void *at, unsigned char value, unsigned size);

/* What the compiler calls for `= {0}`. */
void __aeabi_memclr4(void *at, unsigned size)
{
    MI_CpuFill8(at, 0, size);
}
