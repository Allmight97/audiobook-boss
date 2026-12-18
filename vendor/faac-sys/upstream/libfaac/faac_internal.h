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

/*
 * Private encoder core. What was historically the public faacEnc* C API is now
 * an internal implementation detail behind the sole public API, faac_* in
 * <faac.h>. These declarations are not installed and, lacking FAACAPI, not
 * exported -- the facade in faac_encoder.c is their only caller.
 */

#ifndef FAAC_INTERNAL_H
#define FAAC_INTERNAL_H

#include <stdint.h>
#include "build_defaults.h"

/* meson_options.txt defaults for a build without Meson's config.h. */
#ifndef FAAC_ENCODER_SBR
#define FAAC_ENCODER_SBR 1
#endif
#ifndef FAAC_ENCODER_PS
#define FAAC_ENCODER_PS 0
#endif
#ifndef FAAC_ENCODER_DRC
#define FAAC_ENCODER_DRC 1
#endif

#define FAAC_CFG_VERSION 106

/* MPEG version */
enum { MPEG4 = 0, MPEG2 = 1 };

/* AAC object types this build implements, numbered per the MPEG-4 AOT
 * registry (mirrors the public FAAC_OBJ_* enum in <faac.h>). AUTO defers the
 * choice between LOW and HE_V1 to faacEncApplyConfig. */
enum { AUTO = 0, LOW = 2, HE_V1 = 5, HE_V2 = 29 };

static inline int IsPS(unsigned int obj)
{
#if FAAC_ENCODER_PS
    return obj == HE_V2;
#else
    (void)obj;
    return 0;
#endif
}
static inline int IsSBR(unsigned int obj) { return obj == HE_V1 || IsPS(obj); }

/* PS codes one mono core channel carrying both input channels' budget. */
static inline unsigned int CoreChannels(unsigned int obj, unsigned int n)
{
    return IsPS(obj) ? 1 : n;
}
static inline unsigned long CoreBitrate(unsigned int obj, unsigned long perChannel)
{
    return IsPS(obj) ? 2 * perChannel : perChannel;
}

/* Perceptual noise substitution aggressiveness (see assign_band_codebooks). */
enum { PNSLEVEL_NARROWBAND_MONO = 2, PNSLEVEL_DEFAULT = 4 };

/* PCM input sample format. Named distinctly from the public faac_input_format
 * enumerators (<faac.h>) so the facade can include both headers; faac.c
 * _Static_asserts the two enumerations agree value-for-value. */
enum { INPUT_NULL = 0, INPUT_16BIT, INPUT_24BIT, INPUT_32BIT, INPUT_FLOAT };

/* Block-type control */
enum { SHORTCTL_NORMAL = 0, SHORTCTL_NOSHORT = 1, SHORTCTL_NOLONG = 2 };

enum stream_format { RAW_STREAM = 0, ADTS_STREAM = 1 };

/* Mirrors enum faac_rate_control; faac.c asserts the values agree. */
enum rate_control_mode { RATE_AUTO = 0, RATE_VBR, RATE_ABR, RATE_CBR };

/* 0 is off; the other values are enum faac_drc_profile. */
#define DRC_OFF 0

typedef enum { JOINT_NONE = 0, JOINT_MS, JOINT_IS, JOINT_MIXED } JointMode;

typedef struct faacEncConfiguration
{
    unsigned int mpegVersion;
    unsigned int aacObjectType;
    unsigned int jointmode;
    unsigned int useLfe;
    unsigned int layout;             /* LAYOUT_*: a PCE layout, or by channel count */
    unsigned int useTns;
    unsigned int usePns;             /* level resolved on apply; MPEG-2 forces it off */
    unsigned long bitRate;           /* per channel */
    unsigned int bandWidth;
    unsigned long quantqual;
    unsigned long maxBitRate;        /* per channel, hard per-frame ceiling; 0 = unlimited */
    unsigned int outputFormat;       /* 0 = raw, 1 = ADTS */
    unsigned int inputFormat;
    int shortctl;
    int channel_map[64];             /* MAX_CHANNELS entries; identity by default */
    unsigned int rateControl;        /* enum rate_control_mode; AUTO resolved by facade */
#if FAAC_ENCODER_DRC
    unsigned int drcProfile;         /* enum faac_drc_profile */
    float drcRefLevel;               /* LUFS program reference level */
#endif
} faacEncConfiguration, *faacEncConfigurationPtr;

typedef void *faacEncHandle;

int  faacEncGetVersion(char **id, char **copyright);
int  faacEncGetDecoderSpecificInfo(faacEncHandle hEncoder, unsigned char *buf);
faacEncHandle faacEncOpen(unsigned long sampleRate, unsigned int numChannels,
                          unsigned long *inputSamples, unsigned long *maxOutputBytes);
int  faacEncEncode(faacEncHandle hEncoder, int32_t *inputBuffer, unsigned int samplesInput,
                   unsigned char *outputBuffer, unsigned int bufferSize);
int  faacEncClose(faacEncHandle hEncoder);

#endif /* FAAC_INTERNAL_H */
