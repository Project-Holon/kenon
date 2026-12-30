/*
 * part: mods
 * A mod's own code. kenon compiles the mod's C at the export and links it
 * with mods/api.c, which has the calls of eidos_wasm.h. This is the way in:
 * every frame, every event (rules.c), and the script commands 1000 and 1001.
 */
#include "mods.h"

#define FIELD_COMMANDS 609 /* only the field's scripts have this many */

struct Vm {
    u16 stack, registers;
    int (*const *commands)(struct Vm *vm, void *user);
    u32 count;
    u8 depth, state, compared, pad;
    int (*wait)(struct Vm *vm, void *user);
    const u8 *at;
    u32 *calls, *values;
    void *user;
    int (*hook)(struct Vm *vm, void *user, void *arg, u32 command);
    void *hookArg;
};

extern u16 VM_ReadU16(struct Vm *vm);
extern u32 _GPowerState[]; /* it starts with the frames each Pass Power has left */

/* place: mods */
const struct Mods *mods;

/* The game calls this once in every frame. */
/* replaces: arm9 GPOWER_CountDownTimers */
void new_GPOWER_CountDownTimers(void)
{
    u32 i;

    for (i = 0; i < 13; i++) {
        if (_GPowerState[i] > 1) {
            _GPowerState[i]--;
        }
    }
    if (mods != 0) {
        mods->frame();
    }
}

static int Stop(struct Vm *vm)
{
    vm->state = 0;
    return 0;
}

/* replaces: arm9 VM_Control */
int new_VM_Control(struct Vm *vm)
{
    u32 command;

    if (vm->state == 0) {
        return 0;
    }
    if (vm->state == 2) {
        if (vm->wait != 0) {
            if (vm->wait(vm, vm->user) == 1) {
                vm->wait = 0;
                vm->state = 1;
            }
            return 1;
        }
        vm->state = 1;
    }
    if (vm->state != 1) {
        vm->state = 0;
        return 1;
    }
    for (;;) {
        if (vm->at == 0) {
            return Stop(vm);
        }
        command = VM_ReadU16(vm);
        if ((command == MOD_COMMAND || command == MOD_HAS_COMMAND) && vm->count == FIELD_COMMANDS && mods != 0) {
            if (mods->command(vm, &vm->at, command, vm->user)) {
                return 1;
            }
            continue;
        }
        if (command >= vm->count || (vm->hook != 0 && vm->hook(vm, vm->user, vm->hookArg, command) == 0)) {
            return Stop(vm);
        }
        if (vm->commands[command](vm, vm->user) == 1) {
            return 1;
        }
    }
}
