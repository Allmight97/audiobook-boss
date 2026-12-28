/* The part of FFmpeg, FAAC and FAAD that Blood cannot reach by itself: reading
 * and writing the fields of their structs, and calls that take pointers to
 * pointers. Every decision is made in Blood. Tags cross as `key\0value\0...`.
 * Each int result is an FFmpeg, FAAC or FAAD status, negative on failure. */
#ifndef ABB_MEDIA_SHIM_H
#define ABB_MEDIA_SHIM_H

#include <limits.h>
#include <string.h>

#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/mem.h>

char *abbm_text(const uint8_t *data, size_t size);
int abbm_unpack(AVDictionary **dict, const uint8_t *tags, size_t size);
uint64_t abbm_pack(const AVDictionary *dict, uint8_t *out, size_t room);

#endif
