#include "abb_mac.h"

int32_t abb_mac_prepare(void) { return -1; }
uint32_t abb_mac_attach(const uint8_t *name, uint64_t name_len) {
    (void)name;
    (void)name_len;
    return 0;
}
uint64_t abb_mac_take(uint8_t *out, uint64_t cap) {
    (void)out;
    (void)cap;
    return 0;
}
uint32_t abb_mac_facts(void) { return 1; }
uint64_t abb_mac_screen(void) { return 0; }
uint32_t abb_mac_open(const uint8_t *path, uint64_t path_len) {
    (void)path;
    (void)path_len;
    return 0;
}
