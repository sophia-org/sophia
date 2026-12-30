// Link only into the test executable. Asks for a mapping change that the
// installed filter must not permit.
#include <stddef.h>
#include <sys/mman.h>

#ifndef ADDR
#define ADDR 0
#endif
#ifndef SIZE
#define SIZE 0
#endif
#ifndef ACCESS
#define ACCESS 0
#endif

int __real_mprotect(void *at, size_t size, int access);
int __wrap_mprotect(void *at, size_t size, int access)
{
    return __real_mprotect((char *)at + ADDR, size + SIZE, access | ACCESS);
}
