#ifndef SOPHIA_SS_CONTROL_H
#define SOPHIA_SS_CONTROL_H
#include "../nine_p/ring.h"
#include "../sophia_shell_image.h"
#if SOPHIA_CONTROL_RING
int ss_control_drive(struct sophia_ss_image *, uint64_t now);
int ss_control_reply(struct sophia_ss_image *, const struct sophia_9p_reply *);
int ss_control_side(struct sophia_ss_image *, short *events, uint64_t now);
short ss_control_events(const struct sophia_ss_image *);
int ss_control_pending(const struct sophia_ss_image *);
void ss_control_close(struct sophia_ss_image *);
#endif
#endif
