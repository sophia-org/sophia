#ifndef SOPHIA_R22_SOURCES_H
#define SOPHIA_R22_SOURCES_H
/* Draft shell revision 22: SOPHIA_PIXEL_SOURCE_FDS, the pixel sources that a bar on several
 * outputs inherits, in the order of their numbers. Private like selection.h. */
#include <stddef.h>
#include <stdint.h>

enum { SF_R22_SOURCES = 3 };

/* One to three numbers with single commas: decimal, 3 or more, no leading zero, all
 * different. Returns how many, or -1. */
int sf_r22_sources_parse(const char *list, int fds[SF_R22_SOURCES]);
/* Maps every source or none, each with the checks of sophia_panel_source_map. One file named
 * twice is refused. Returns 0 or -1. The caller keeps the descriptors and can close them. */
int sf_r22_sources_map(const int *fds, int count, uint8_t *maps[SF_R22_SOURCES]);
void sf_r22_sources_unmap(uint8_t *maps[SF_R22_SOURCES]);
#endif
