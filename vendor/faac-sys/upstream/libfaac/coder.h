/*
 * FAAC - Freeware Advanced Audio Coder
 * Copyright (C) 2001 Menno Bakker
 *
 * This library is free software; you can redistribute it and/or
 * modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 2.1 of the License, or (at your option) any later version.
 *
 * This library is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
 * Lesser General Public License for more details.
 */

#ifndef CODER_H
#define CODER_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif /* __cplusplus */

#define FRAME_LEN 1024
#define AAC_MAX_BITS_PER_CH 6144
#define BLOCK_LEN_LONG 1024
#define BLOCK_LEN_SHORT 128

#define NSFB_LONG  51
#define NSFB_SHORT 15
#define MAX_SHORT_WINDOWS 8
#define MAX_SCFAC_BANDS ((NSFB_SHORT+1)*MAX_SHORT_WINDOWS)

enum WINDOW_TYPE {
    ONLY_LONG_WINDOW,
    LONG_SHORT_WINDOW,
    ONLY_SHORT_WINDOW,
    SHORT_LONG_WINDOW
};

/* ics_info window_shape, as the decoder names them. */
enum { SINE_WINDOW = 0, KBD_WINDOW = 1 };

/* Array bounds, sized to what this encoder actually emits rather than to what
 * the spec permits: one filter per long window at a fixed order (tns.c's
 * TNS_LPC_ORDER), never the spec's 4 filters at order 20. Both are checked
 * against the bitstream field widths by _Static_asserts in channels.c, which
 * this header can't include without a cycle. */
#define TNS_MAX_ORDER 8
#define TNS_MAX_FILTERS 1
#define DEF_TNS_COEFF_THRESH 0.1f
#define DEF_TNS_COEFF_RES 4
#define DEF_TNS_RES_OFFSET 3

typedef struct {
    uint8_t order;                        /* Filter order */
    uint8_t direction;                    /* Filtering direction */
    uint8_t coefCompress;                 /* Are coeffs compressed? */
    uint8_t length;                       /* Length, in bands */
    int8_t index[TNS_MAX_ORDER+1];         /* Quantized reflection-coeff indices */
} TnsFilterData;

typedef struct {
    int numFilters;                             /* Number of filters */
    int coefResolution;                         /* Coefficient resolution */
    TnsFilterData tnsFilter[TNS_MAX_FILTERS];    /* TNS filters */
} TnsWindowData;

typedef struct {
    int tnsDataPresent;
    int tnsMinBandNumberLong;
    int tnsMaxBandsLong;
    int tnsNumSwbLong;      /* full swb count for the sample rate (decoder's num_swb) */
    TnsWindowData windowData;   /* long-only: one window per frame, not per-short-window */
} TnsInfo;

/* Per-band stereo flags, kept in one byte per band. */
enum {
    BAND_MS = 1,       /* the band is coded as M/S */
    BAND_COHERENT = 2  /* left and right correlate in phase (set by the stereo decision) */
};

typedef struct CoderInfo {
    int block_type;
    int desired_block_type;
    /* ics_info window_shape of this frame: SINE_WINDOW or KBD_WINDOW. */
    int window_shape;

    int global_gain;
    int sf[MAX_SCFAC_BANDS];
    uint8_t book[MAX_SCFAC_BANDS]; /* HCB_ZERO through HCB_NONE (0..16) */
    int bandcnt;
    int sfbn;
    /* Bands from this index up are forced to HCB_ZERO: the last-resort size
     * cut once quality is already at its floor. Past the coded bands = off. */
    int zeroFrom;
    /* Points at the encoder's prebuilt long or short table (frame.c); the
     * contents depend only on the sample rate and the coded bandwidth, so
     * there is one of each per encoder rather than one per channel. */
    const int *sfb_offset;

    struct {
        int n;
        int len[MAX_SHORT_WINDOWS];
    } groups;
    float temporal_gain[MAX_SHORT_WINDOWS];

    TnsInfo tnsInfo;

    struct CoderInfo *partner;            /* common-window CPE: the right channel, set on the left */

    /* Set by M/S (stereo.c). */
    int useRef;                           /* quantize against refTotal[] */
    float refTotal[MAX_SHORT_WINDOWS];    /* per group: L/R energy before M/S */
    float msEl[MAX_SCFAC_BANDS];          /* M/S band: this channel's L/R energy; 0 = not M/S */
    const float *msPeer;                  /* the other channel's msEl[] */
    uint8_t *bandFlags;                   /* the element's msInfo.flags[], set on the left */

    /* worst case: one codeword with two escapes per two spectral lines */
#define DATASIZE (3*FRAME_LEN/2)

    /* Escape suffixes need at most 21 bits; the top byte holds the length. */
    uint32_t s[DATASIZE];
    int datacnt;
} CoderInfo;

typedef struct {
  unsigned long sampling_rate;  /* the following entries are for this sampling rate */
  int num_cb_long;
  int num_cb_short;
  uint8_t cb_width_long[NSFB_LONG];
  uint8_t cb_width_short[NSFB_SHORT];
} SR_INFO;

/* Scalefactor-band layout per sampling_rate_index, shared by frame.c and sbr.c. */
extern SR_INFO srInfo[12 + 1];

#ifdef __cplusplus
}
#endif /* __cplusplus */

#endif /* CODER_H */
