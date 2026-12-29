// Test the image's own compiler independently of the statically linked launcher.
#include <dlfcn.h>
#include <stdio.h>

struct sandbox_profile;
struct sandbox_params;

int main(void) {
    void *lib = dlopen("/usr/lib/libsandbox.1.dylib", RTLD_NOW | RTLD_LOCAL);
    if (!lib) {
        fprintf(stderr, "libsandbox: %s\n", dlerror());
        return 1;
    }
    struct sandbox_params *(*create)(void) = dlsym(lib, "sandbox_create_params");
    int (*set)(struct sandbox_params *, const char *, const char *) = dlsym(lib, "sandbox_set_param");
    void (*destroy)(struct sandbox_params *) = dlsym(lib, "sandbox_free_params");
    struct sandbox_profile *(*compile)(const char *, struct sandbox_params *, char **) =
        dlsym(lib, "sandbox_compile_string");
    void (*release)(struct sandbox_profile *) = dlsym(lib, "sandbox_free_profile");
    if (!create || !set || !destroy || !compile || !release) {
        fputs("libsandbox missing profile or parameter functions\n", stderr);
        return 2;
    }
    struct sandbox_params *params = create();
    if (!params || set(params, "INPUT", "/test-input/check-library"))
        return 3;
    char *error = NULL;
    struct sandbox_profile *profile = compile(
        "(version 1)(deny default)(allow file-read* (literal (param \"INPUT\")))", params, &error);
    destroy(params);
    if (!profile) {
        fprintf(stderr, "libsandbox: %s\n", error ? error : "compile failed");
        return 4;
    }
    release(profile);
    dlclose(lib);
    puts("SOPHIA_LIBRARY_OK");
    return 0;
}
