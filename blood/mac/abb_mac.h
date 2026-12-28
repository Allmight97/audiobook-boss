#pragma once
#include <stdint.h>

// Call before BloodUI opens a window, so files that launched the app are kept.
// Returns a descriptor that becomes readable when an event is waiting, or -1.
int32_t abb_mac_prepare(void);
// Call once after the window opens. Returns 1 when drops and the menu are installed.
uint32_t abb_mac_attach(const uint8_t *name, uint64_t name_len);
// Copies the oldest event and returns its length, or 0 when none waits. When `cap` is
// too small, returns the needed length and keeps the event.
uint64_t abb_mac_take(uint8_t *out, uint64_t cap);
// Bit 0: the system is dark. Bit 1: the system asks for reduced motion.
uint32_t abb_mac_facts(void);
// The main screen's free area in points: width in the high half, height in the low, 0 if unknown.
uint64_t abb_mac_screen(void);
// Opens a file in the app macOS uses for it. Returns 1 when one was found.
uint32_t abb_mac_open(const uint8_t *path, uint64_t path_len);
