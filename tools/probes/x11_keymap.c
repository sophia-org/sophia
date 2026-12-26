/* What an X client makes of the server's keyboard, read with libX11 and with
 * xkbcommon's x11 module, never with Sophia's own code. DISPLAY names the server.
 *
 *   x11_keymap map LAYOUT      compares the whole served map, for every key,
 *                              group and modifier set, with xkbcommon's own
 *                              compilation of LAYOUT
 *   x11_keymap key CODE MODIFIERS GROUP
 *                              the keysym libX11 gives that key
 *   x11_keymap core CODE [KEYSYM...]
 *                              the key's core row, first rewritten if given
 *   x11_keymap state           the keyboard state each query request reports
 *   x11_keymap lock GROUP      asks for that group; prints the error, if any
 *   x11_keymap keys PARENT CHILD [GRAB]
 *                              opens a window with a focused child and prints
 *                              each key event and the window it names. PARENT
 *                              and CHILD are selections: p and r for core
 *                              presses and releases, P and R for XI2 ones, -
 *                              for none. GRAB takes key 38 (K) or the whole
 *                              keyboard (B) on the child, or the same through
 *                              XI2 (G, D) with P and R for the grab's mask;
 *                              with o for owner events
 *   x11_keymap watch [xi]      opens a window and prints one line for each key
 *                              press and each XKB StateNotify, until killed;
 *                              with xi, XI2 key presses instead of core ones
 *
 * Driven by crates/sophia-x-authority/tests/keymap_reader.rs. */
#include <X11/XKBlib.h>
#include <X11/Xlib.h>
#include <X11/extensions/XInput2.h>
#include <X11/Xutil.h>
#include <X11/Xlib-xcb.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <xkbcommon/xkbcommon-x11.h>

static int faults;

#define CHECK(ok, ...)                                                                                                 \
    do {                                                                                                               \
        if (!(ok) && ++faults <= 20)                                                                                   \
            printf(__VA_ARGS__);                                                                                       \
    } while (0)

static xkb_keysym_t wanted_sym(struct xkb_keymap *k, struct xkb_state *s, unsigned key, unsigned group) {
    const xkb_keysym_t *syms;
    if (group >= xkb_keymap_num_layouts_for_key(k, key))
        return NoSymbol;
    return xkb_keymap_key_get_syms_by_level(k, key, group, xkb_state_key_get_level(s, key, group), &syms) ? syms[0]
                                                                                                        : NoSymbol;
}

/* Every name must be one the server can give back. */
static void check_name(Display *d, Atom atom, const char *what) {
    char *name = atom ? XGetAtomName(d, atom) : NULL;
    CHECK(name && *name, "%s has no name\n", what);
    if (name)
        XFree(name);
}

static void check_names(Display *d, XkbDescPtr x, struct xkb_keymap *want) {
    unsigned groups = xkb_keymap_num_layouts(want);
    CHECK(XkbGetNames(d, XkbAllNamesMask, x) == Success, "GetNames failed\n");
    CHECK(XkbGetControls(d, XkbAllControlsMask, x) == Success, "GetControls failed\n");
    CHECK(x->ctrls->num_groups == groups, "GetControls states %u groups, not %u\n", x->ctrls->num_groups, groups);
    for (unsigned group = 0; group < XkbNumKbdGroups; group++) {
        char *name = x->names->groups[group] ? XGetAtomName(d, x->names->groups[group]) : NULL;
        const char *named = group < groups ? xkb_keymap_layout_get_name(want, group) : NULL;
        CHECK(!name == !named && (!name || !strcmp(name, named)), "group %u is named %s\n", group, name ? name : "-");
        if (name)
            XFree(name);
    }
    const char *canonical[] = {"ONE_LEVEL", "TWO_LEVEL", "ALPHABETIC", "KEYPAD"};
    for (int t = 0; t < x->map->num_types; t++) {
        XkbKeyTypePtr type = &x->map->types[t];
        check_name(d, type->name, "a type");
        for (int level = 0; level < type->num_levels; level++)
            check_name(d, type->level_names[level], "a level");
        if (t < 4) {
            char *name = XGetAtomName(d, type->name);
            CHECK(!strcmp(name, canonical[t]), "type %d is named %s\n", t, name);
            XFree(name);
        }
    }
}

/* GetKbdByName nests the replies GetMap gives alone. */
static void check_by_name(Display *d, XkbDescPtr x) {
    XkbDescPtr n = XkbGetKeyboardByName(d, XkbUseCoreKbd, NULL, XkbGBN_ClientSymbolsMask | XkbGBN_TypesMask, 0, False);
    CHECK(n && n->map, "GetKbdByName gave no map\n");
    if (!n || !n->map)
        return;
    CHECK(n->map->num_types == x->map->num_types, "GetKbdByName gives %d types\n", n->map->num_types);
    for (int key = 8; key <= 255; key++) {
        int count = XkbKeyNumSyms(x, key);
        CHECK(XkbKeyNumSyms(n, key) == count && XkbKeyGroupInfo(n, key) == XkbKeyGroupInfo(x, key) &&
                  !memcmp(XkbKeySymsPtr(n, key), XkbKeySymsPtr(x, key), count * sizeof(KeySym)) &&
                  (!n->map->modmap || n->map->modmap[key] == x->map->modmap[key]),
              "GetKbdByName differs on key %d\n", key);
    }
}

/* Core rows: the first two levels of groups 1 and 2, then their further ones,
 * then groups 3 and 4. A key of one group has it as every group, as far as the
 * row reaches. */
static void check_core(Display *d, XkbDescPtr x) {
    int width, total = 2;
    KeySym *rows = XGetKeyboardMapping(d, 8, 248, &width);
    XModifierKeymap *modifiers = XGetModifierMapping(d);
    unsigned char modmap[256] = {0};
    for (int i = 0; i < 8 * modifiers->max_keypermod; i++)
        if (modifiers->modifiermap[i])
            modmap[modifiers->modifiermap[i]] |= 1 << (i / modifiers->max_keypermod);
    for (int key = 8; key <= 255; key++)
        if (XkbKeyNumGroups(x, key) > total)
            total = XkbKeyNumGroups(x, key);
    for (int key = 8; key <= 255; key++) {
        KeySym want[64] = {0}, *row = rows + (key - 8) * width;
        int groups = XkbKeyNumGroups(x, key), rest = 4, own = 0;
        CHECK(modmap[key] == (x->map->modmap ? x->map->modmap[key] : 0), "core and XKB modifiers differ on key %d\n",
              key);
        for (int group = 0; group < total && groups; group++) {
            int from = groups == 1 ? 0 : group, levels = from < groups ? XkbKeyGroupWidth(x, key, from) : 0;
            for (int level = 0; level < levels; level++)
                want[group < 2 && level < 2 ? group * 2 + level : rest++] = XkbKeySymEntry(x, key, level, from);
            if (group < groups)
                own = rest;
        }
        CHECK(own <= width, "core key %d has %d symbols and a row of %d\n", key, own, width);
        for (int at = 0; at < width; at++)
            CHECK(row[at] == want[at], "core key %d has %lx at %d, not %lx\n", key, row[at], at, want[at]);
    }
    XFreeModifiermap(modifiers);
    XFree(rows);
}

static int map(Display *d, const char *layout) {
    xcb_connection_t *c = XGetXCBConnection(d);
    struct xkb_context *context = xkb_context_new(XKB_CONTEXT_NO_ENVIRONMENT_NAMES);
    struct xkb_rule_names names = {"evdev", "pc105", layout, "", ""};
    struct xkb_keymap *want = xkb_keymap_new_from_names(context, &names, 0);
    if (!xkb_x11_setup_xkb_extension(c, 1, 0, 0, NULL, NULL, NULL, NULL))
        return 3;
    struct xkb_keymap *served = xkb_x11_keymap_new_from_device(context, c, xkb_x11_get_core_keyboard_device_id(c), 0);
    XkbDescPtr x = XkbGetMap(d, XkbAllClientInfoMask, XkbUseCoreKbd);
    if (!want || !served || !x) {
        printf("a client could not read the keymap\n");
        return 1;
    }
    struct xkb_state *w = xkb_state_new(want), *s = xkb_state_new(served);
    unsigned groups = xkb_keymap_num_layouts(want), checked = 0;
    CHECK(xkb_keymap_num_layouts(served) == groups, "xkbcommon reads %u groups\n", xkb_keymap_num_layouts(served));
    for (unsigned group = 0; group < groups; group++)
        for (unsigned mods = 0; mods < 256; mods++) {
            xkb_state_update_mask(w, mods, 0, 0, 0, 0, group);
            xkb_state_update_mask(s, mods, 0, 0, 0, 0, group);
            for (unsigned key = 8; key < 256; key++, checked++) {
                /* A group the key has not got is brought into range by the reader. */
                unsigned held = xkb_keymap_num_layouts_for_key(want, key);
                xkb_keysym_t sym = held ? wanted_sym(want, w, key, group < held ? group : group % held) : NoSymbol;
                unsigned used = xkb_state_key_get_consumed_mods(w, key) & 0xff, left = ~0u;
                CHECK(xkb_state_key_get_one_sym(s, key) == xkb_state_key_get_one_sym(w, key),
                      "xkbcommon: key %u group %u modifiers %02x\n", key, group, mods);
                CHECK((xkb_state_key_get_consumed_mods(s, key) & 0xff) == used,
                      "xkbcommon: key %u group %u modifiers %02x consumes others\n", key, group, mods);
                KeySym got = NoSymbol;
                XkbTranslateKeyCode(x, key, XkbBuildCoreState(mods, group), &left, &got);
                CHECK(got == sym, "libX11: key %u group %u modifiers %02x gives %lx, not %x\n", key, group, mods, got,
                      sym);
            }
        }
    check_names(d, x, want);
    check_by_name(d, x);
    check_core(d, x);
    printf("groups %u checked %u faults %d\n", groups, checked, faults);
    return faults != 0;
}

static int key(Display *d, char **argv) {
    KeySym sym = NoSymbol;
    unsigned left;
    XkbDescPtr x = XkbGetMap(d, XkbAllClientInfoMask, XkbUseCoreKbd);
    XkbTranslateKeyCode(x, atoi(argv[2]), XkbBuildCoreState(strtoul(argv[3], NULL, 0), atoi(argv[4])), &left, &sym);
    puts(sym ? XKeysymToString(sym) : "NoSymbol");
    return 0;
}

static int core(Display *d, int argc, char **argv) {
    int code = atoi(argv[2]), width;
    KeySym written[255];
    for (int i = 3; i < argc; i++)
        written[i - 3] = XStringToKeysym(argv[i]);
    if (argc > 3)
        XChangeKeyboardMapping(d, code, argc - 3, written, 1);
    KeySym *row = XGetKeyboardMapping(d, code, 1, &width);
    while (width > 0 && row[width - 1] == NoSymbol)
        width--;
    for (int i = 0; i < width; i++)
        printf("%s%s", i ? " " : "", row[i] ? XKeysymToString(row[i]) : "NoSymbol");
    puts("");
    check_core(d, XkbGetMap(d, XkbAllClientInfoMask, XkbUseCoreKbd));
    return faults != 0;
}

static int state(Display *d) {
    XkbStateRec s;
    Window root, child;
    int x, y;
    unsigned mask;
    double fx, fy;
    XIButtonState buttons;
    XIModifierState mods;
    XIGroupState group;
    XkbGetState(d, XkbUseCoreKbd, &s);
    printf("xkb mods=%x group=%d base_group=%d latched_group=%d locked_group=%d lookup=%x", s.mods, s.group,
           s.base_group, s.latched_group, s.locked_group, s.lookup_mods);
    XQueryPointer(d, DefaultRootWindow(d), &root, &child, &x, &y, &x, &y, &mask);
    printf(" core=%x", mask);
    XIQueryPointer(d, 2, DefaultRootWindow(d), &root, &child, &fx, &fy, &fx, &fy, &buttons, &mods, &group);
    printf(" xi mods=%x group=%d locked_group=%d\n", mods.effective, group.effective, group.locked);
    return 0;
}

static int refused(Display *d, XErrorEvent *e) {
    (void)d;
    printf("error %d\n", e->error_code);
    return 0;
}

static int lock(Display *d, int group) {
    XSetErrorHandler(refused);
    XkbLockGroup(d, XkbUseCoreKbd, group);
    XSync(d, False);
    return 0;
}

static void select_xi(Display *d, Window w) {
    unsigned char mask[XIMaskLen(XI_LASTEVENT)] = {0};
    XIEventMask events = {XIAllMasterDevices, sizeof(mask), mask};
    int major = 2, minor = 2;
    XIQueryVersion(d, &major, &minor);
    XISetMask(mask, XI_KeyPress);
    XISetMask(mask, XI_KeyRelease);
    XISelectEvents(d, w, &events, 1);
}

static void print_xi(XIDeviceEvent *e) {
    printf("xi press key=%d mods=%x group=%d locked_group=%d\n", e->detail, e->mods.effective, e->group.effective,
           e->group.locked);
}

static void select_keys(Display *d, Window w, const char *selection) {
    long core = ExposureMask;
    unsigned char mask[XIMaskLen(XI_LASTEVENT)] = {0};
    XIEventMask events = {XIAllMasterDevices, sizeof(mask), mask};
    if (strchr(selection, 'p'))
        core |= KeyPressMask;
    if (strchr(selection, 'r'))
        core |= KeyReleaseMask;
    if (strchr(selection, 'P'))
        XISetMask(mask, XI_KeyPress);
    if (strchr(selection, 'R'))
        XISetMask(mask, XI_KeyRelease);
    XSelectInput(d, w, core);
    XISelectEvents(d, w, &events, 1);
}

/* The grab named by GRAB, on the focused window. */
static void grab_keys(Display *d, Window w, const char *grab) {
    int owner_events = strchr(grab, 'o') != NULL;
    unsigned char mask[XIMaskLen(XI_LASTEVENT)] = {0};
    XIEventMask events = {3, sizeof(mask), mask};
    XIGrabModifiers any = {XIAnyModifier, 0};
    if (strchr(grab, 'P'))
        XISetMask(mask, XI_KeyPress);
    if (strchr(grab, 'R'))
        XISetMask(mask, XI_KeyRelease);
    if (*grab == 'K')
        XGrabKey(d, 38, 0, w, owner_events, GrabModeAsync, GrabModeAsync);
    if (*grab == 'B')
        XGrabKeyboard(d, w, owner_events, GrabModeAsync, GrabModeAsync, CurrentTime);
    if (*grab == 'G')
        XIGrabKeycode(d, 3, 38, w, GrabModeAsync, GrabModeAsync, owner_events, &events, 1, &any);
    if (*grab == 'D')
        XIGrabDevice(d, 3, w, CurrentTime, None, GrabModeAsync, GrabModeAsync, owner_events, &events);
}

static void keys(Display *d, const char *on_parent, const char *on_child, const char *grab) {
    int opcode, event, error, major = 2, minor = 2;
    XQueryExtension(d, "XInputExtension", &opcode, &event, &error);
    XIQueryVersion(d, &major, &minor);
    Window parent = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 200, 120, 0, 0, 0x257ab3);
    Window child = XCreateSimpleWindow(d, parent, 0, 0, 100, 100, 0, 0, 0x257ab3);
    select_keys(d, parent, on_parent);
    select_keys(d, child, on_child);
    XMapWindow(d, child);
    XMapWindow(d, parent);
    int focused = 0;
    for (;;) {
        XEvent e;
        XNextEvent(d, &e);
        if (e.type == Expose) {
            XClearWindow(d, e.xexpose.window);
            XFlush(d);
        }
        if (e.type == Expose && !focused) {
            focused = 1;
            XSetInputFocus(d, child, RevertToParent, CurrentTime);
            grab_keys(d, child, grab);
            XSync(d, False);
            puts("ready");
        } else if (e.type == KeyPress || e.type == KeyRelease) {
            printf("core %s %u on %s\n", e.type == KeyPress ? "press" : "release", e.xkey.keycode,
                   e.xkey.window == parent ? "parent" : "child");
        } else if (e.type == GenericEvent && XGetEventData(d, &e.xcookie)) {
            XIDeviceEvent *key = e.xcookie.data;
            printf("xi %s %d on %s\n", key->evtype == XI_KeyPress ? "press" : "release", key->detail,
                   key->event == parent ? "parent" : "child");
            XFreeEventData(d, &e.xcookie);
        }
        fflush(stdout);
    }
}

static int watch(Display *d, int xi) {
    int opcode, event_base, error_base, major = XkbMajorVersion, minor = XkbMinorVersion;
    if (!XkbQueryExtension(d, &opcode, &event_base, &error_base, &major, &minor))
        return 3;
    Window w = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 200, 120, 0, 0, 0x257ab3);
    XSelectInput(d, w, ExposureMask | (xi ? 0 : KeyPressMask));
    XkbSelectEventDetails(d, XkbUseCoreKbd, XkbStateNotify, XkbAllStateComponentsMask, XkbAllStateComponentsMask);
    if (xi)
        select_xi(d, w);
    XMapWindow(d, w);
    for (;;) {
        XEvent e;
        XNextEvent(d, &e);
        if (e.type == Expose) {
            XClearWindow(d, w);
            XFlush(d);
        } else if (e.type == GenericEvent && XGetEventData(d, &e.xcookie)) {
            if (e.xcookie.evtype == XI_KeyPress)
                print_xi(e.xcookie.data);
            XFreeEventData(d, &e.xcookie);
        } else if (e.type == KeyPress && !xi) {
            printf("press key=%u state=%x\n", e.xkey.keycode, e.xkey.state);
        } else if (e.type == event_base) {
            XkbStateNotifyEvent *s = &((XkbEvent *)&e)->state;
            printf("notify changed=%x mods=%x group=%d base_group=%d latched_group=%d locked_group=%d "
                   "buttons=%x key=%u event=%d\n",
                   s->changed, s->mods, s->group, s->base_group, s->latched_group, s->locked_group,
                   s->ptr_buttons, s->keycode, s->event_type);
        }
        fflush(stdout);
    }
}

int main(int argc, char **argv) {
    Display *d = XOpenDisplay(NULL);
    if (!d) {
        fputs("x11_keymap: cannot connect to the X server\n", stderr);
        return 2;
    }
    if (argc >= 2 && !strcmp(argv[1], "watch"))
        return watch(d, argc > 2);
    if (argc >= 4 && !strcmp(argv[1], "keys"))
        keys(d, argv[2], argv[3], argc > 4 ? argv[4] : "");
    if (argc == 2 && !strcmp(argv[1], "state"))
        return state(d);
    if (argc == 3 && !strcmp(argv[1], "lock"))
        return lock(d, atoi(argv[2]));
    if (argc == 3 && !strcmp(argv[1], "map"))
        return map(d, argv[2]);
    if (argc == 5 && !strcmp(argv[1], "key"))
        return key(d, argv);
    if (argc >= 3 && !strcmp(argv[1], "core"))
        return core(d, argc, argv);
    fputs("usage: x11_keymap map LAYOUT | key CODE MODIFIERS GROUP | core CODE [KEYSYM...] | state | lock GROUP | watch [xi] | keys PARENT CHILD [GRAB]\n", stderr);
    return 2;
}
