/* Audio frames, encoders, decoders and the resampler. */
#include <libavutil/channel_layout.h>
#include <libavutil/opt.h>
#include <libswresample/swresample.h>

#include "faac.h"
#include "faad3.h"
#include "shim.h"

/* ---- Audio frames ---- */

typedef struct Sound {
    uint64_t mask; /* 0: the channels have no known order */
    int32_t format, rate, channels, samples;
} Sound;

static int layout_of(const Sound *s, AVChannelLayout *to)
{
    if (s->mask)
        return av_channel_layout_from_mask(to, s->mask);
    *to = (AVChannelLayout){ .order = AV_CHANNEL_ORDER_UNSPEC, .nb_channels = s->channels };
    return 0;
}

static void sound_of(Sound *s, int format, int rate, int samples, const AVChannelLayout *layout)
{
    s->mask = layout->order == AV_CHANNEL_ORDER_NATIVE ? layout->u.mask : 0;
    s->format = format;
    s->rate = rate;
    s->channels = layout->nb_channels;
    s->samples = samples;
}

uint64_t abbm_default_mask(int32_t channels)
{
    AVChannelLayout layout = { 0 };
    av_channel_layout_default(&layout, channels);
    return layout.order == AV_CHANNEL_ORDER_NATIVE ? layout.u.mask : 0;
}

void abbm_frame_free(AVFrame *f)
{
    av_frame_free(&f);
}

void abbm_frame_get(const AVFrame *f, Sound *s)
{
    sound_of(s, f->format, f->sample_rate, f->nb_samples, &f->ch_layout);
}

/* Gives `f` an empty buffer of this shape. */
int32_t abbm_frame_shape(AVFrame *f, const Sound *s, int64_t pts)
{
    int code;
    av_frame_unref(f);
    f->format = s->format;
    f->sample_rate = s->rate;
    f->nb_samples = s->samples;
    f->pts = pts;
    code = layout_of(s, &f->ch_layout);
    return code < 0 ? code : av_frame_get_buffer(f, 0);
}

/* Moves whole float planes between `f` and one flat array: plane after plane
 * for planar floats, interleaved for packed ones. 16-bit samples become floats
 * and back without loss. */
int32_t abbm_frame_read(const AVFrame *f, float *out, size_t room)
{
    size_t channels = f->ch_layout.nb_channels, n = f->nb_samples;
    if (room != channels * n)
        return AVERROR(EINVAL);
    if (f->format == AV_SAMPLE_FMT_FLTP) {
        for (size_t c = 0; c < channels; c++)
            memcpy(out + c * n, f->extended_data[c], n * sizeof(float));
    } else if (f->format == AV_SAMPLE_FMT_FLT) {
        memcpy(out, f->extended_data[0], room * sizeof(float));
    } else if (f->format == AV_SAMPLE_FMT_S16) {
        const int16_t *in = (const int16_t *)f->extended_data[0];
        for (size_t i = 0; i < room; i++)
            out[i] = in[i] / 32768.0f;
    } else {
        return AVERROR(EINVAL);
    }
    return 0;
}

int32_t abbm_frame_write(AVFrame *f, const float *in, size_t count)
{
    size_t channels = f->ch_layout.nb_channels, n = f->nb_samples;
    if (count != channels * n)
        return AVERROR(EINVAL);
    if (f->format == AV_SAMPLE_FMT_FLTP) {
        for (size_t c = 0; c < channels; c++)
            memcpy(f->extended_data[c], in + c * n, n * sizeof(float));
    } else if (f->format == AV_SAMPLE_FMT_FLT) {
        memcpy(f->extended_data[0], in, count * sizeof(float));
    } else if (f->format == AV_SAMPLE_FMT_S16) {
        int16_t *out = (int16_t *)f->extended_data[0];
        for (size_t i = 0; i < count; i++)
            out[i] = av_clip_int16(in[i] * 32768.0f);
    } else {
        return AVERROR(EINVAL);
    }
    return 0;
}

/* ---- Codecs ---- */

typedef struct CodecFacts {
    int64_t bit_rate;
    Sound sound;
    int32_t codec, profile, frame_size, tb_num, tb_den, by_quality;
} CodecFacts;

/* The decoder for a stream; an empty name means FFmpeg's default. `code` 1
 * means this build has no such decoder. */
AVCodecContext *abbm_decoder_open(AVFormatContext *input, uint32_t index,
                                  const uint8_t *name, size_t name_size, int32_t *code)
{
    const AVStream *s = input->streams[index];
    char *wanted = abbm_text(name, name_size);
    AVCodecContext *ctx = avcodec_alloc_context3(NULL);
    const AVCodec *codec = NULL;
    *code = ctx && wanted ? avcodec_parameters_to_context(ctx, s->codecpar) : AVERROR(ENOMEM);
    if (*code >= 0) {
        ctx->pkt_timebase = s->time_base;
        codec = name_size ? avcodec_find_decoder_by_name(wanted) : avcodec_find_decoder(ctx->codec_id);
        *code = codec ? avcodec_open2(ctx, codec, NULL) : 1;
    }
    av_free(wanted);
    if (*code)
        avcodec_free_context(&ctx);
    return ctx;
}

AVCodecContext *abbm_encoder_open(const uint8_t *name, size_t name_size, const CodecFacts *want,
                                  int32_t compression, uint32_t global_header,
                                  const uint8_t *options, size_t options_size,
                                  uint8_t *unused, size_t unused_room, int32_t *code)
{
    AVDictionary *dict = NULL;
    char *wanted = abbm_text(name, name_size);
    const AVCodec *codec = wanted ? avcodec_find_encoder_by_name(wanted) : NULL;
    AVCodecContext *ctx = codec ? avcodec_alloc_context3(NULL) : NULL;
    *code = !codec ? 1 : !ctx ? AVERROR(ENOMEM) : abbm_unpack(&dict, options, options_size);
    if (*code >= 0 && ctx) {
        ctx->codec_type = AVMEDIA_TYPE_AUDIO;
        ctx->sample_rate = want->sound.rate;
        ctx->sample_fmt = want->sound.format;
        ctx->time_base = (AVRational){ 1, want->sound.rate };
        ctx->bit_rate = want->bit_rate;
        if (compression >= 0)
            ctx->compression_level = compression;
        if (global_header)
            ctx->flags = AV_CODEC_FLAG_GLOBAL_HEADER;
        *code = layout_of(&want->sound, &ctx->ch_layout);
        if (*code >= 0)
            *code = avcodec_open2(ctx, codec, &dict);
    }
    abbm_pack(dict, unused, unused_room);
    av_dict_free(&dict);
    av_free(wanted);
    if (*code)
        avcodec_free_context(&ctx);
    return ctx;
}

void abbm_codec_free(AVCodecContext *ctx)
{
    avcodec_free_context(&ctx);
}

void abbm_codec_get(const AVCodecContext *ctx, CodecFacts *f)
{
    AVRational tb = av_codec_is_decoder(ctx->codec) ? ctx->pkt_timebase : ctx->time_base;
    f->bit_rate = ctx->bit_rate;
    sound_of(&f->sound, ctx->sample_fmt, ctx->sample_rate, 0, &ctx->ch_layout);
    f->codec = ctx->codec_id;
    f->profile = ctx->profile;
    f->frame_size = ctx->frame_size;
    f->tb_num = tb.num;
    f->tb_den = tb.den;
    f->by_quality = !!(ctx->flags & AV_CODEC_FLAG_QSCALE);
}

const char *abbm_codec_name(const AVCodecContext *ctx)
{
    return ctx->codec->name;
}

int32_t abbm_codec_option(AVCodecContext *ctx, const uint8_t *name, size_t size, int64_t *value)
{
    char *wanted = abbm_text(name, size);
    int code = wanted ? av_opt_get_int(ctx, wanted, AV_OPT_SEARCH_CHILDREN, value) : AVERROR(ENOMEM);
    av_free(wanted);
    return code;
}

/* Whether this build has the encoder and it knows every option. */
int32_t abbm_encoder_takes(const uint8_t *name, size_t name_size, const uint8_t *options, size_t size)
{
    AVDictionary *dict = NULL;
    const AVDictionaryEntry *e = NULL;
    char *wanted = abbm_text(name, name_size);
    const AVCodec *codec = wanted ? avcodec_find_encoder_by_name(wanted) : NULL;
    AVCodecContext *ctx = codec ? avcodec_alloc_context3(codec) : NULL;
    int takes = ctx && abbm_unpack(&dict, options, size) >= 0;
    while (takes && (e = av_dict_iterate(dict, e)))
        takes = av_opt_set(ctx, e->key, e->value, AV_OPT_SEARCH_CHILDREN) >= 0;
    avcodec_free_context(&ctx);
    av_dict_free(&dict);
    av_free(wanted);
    return takes;
}

int32_t abbm_has_decoder(int32_t codec, const uint8_t *name, size_t size)
{
    char *wanted = abbm_text(name, size);
    int has = wanted && (size ? avcodec_find_decoder_by_name(wanted) : avcodec_find_decoder(codec));
    av_free(wanted);
    return has;
}

/* `decoder`, when given, lends its own layout, which `from` may not express. */
SwrContext *abbm_resampler_open(const AVCodecContext *decoder, const Sound *from, const Sound *to, int32_t *code)
{
    AVChannelLayout in = { 0 }, out = { 0 };
    SwrContext *swr = NULL;
    *code = decoder ? av_channel_layout_copy(&in, &decoder->ch_layout) : layout_of(from, &in);
    if (*code >= 0)
        *code = layout_of(to, &out);
    if (*code >= 0)
        *code = swr_alloc_set_opts2(&swr, &out, to->format, to->rate, &in, from->format, from->rate, 0, NULL);
    /* Keeps a downmix from clipping: the matrix is scaled to at most full scale. */
    if (*code >= 0)
        *code = av_opt_set(swr, "rematrix_maxval", "1", 0);
    if (*code >= 0)
        *code = swr_init(swr);
    if (*code < 0)
        swr_free(&swr);
    av_channel_layout_uninit(&in);
    av_channel_layout_uninit(&out);
    return swr;
}

void abbm_resampler_free(SwrContext *swr)
{
    swr_free(&swr);
}

/* A source that names no channel order gets the usual one for its count, so
 * that its frames match the layout the resampler is given. */
void abbm_decoder_default_layout(AVCodecContext *ctx)
{
    int channels = ctx->ch_layout.nb_channels;
    if (ctx->ch_layout.order == AV_CHANNEL_ORDER_UNSPEC && channels > 0) {
        av_channel_layout_uninit(&ctx->ch_layout);
        av_channel_layout_default(&ctx->ch_layout, channels);
    }
}

int32_t abbm_resample(SwrContext *swr, AVFrame *out, int32_t rate, const AVFrame *in)
{
    out->sample_rate = rate;
    return swr_convert_frame(swr, out, in);
}

/* ---- FAAC and FAAD ---- */

typedef struct FaacFacts {
    uint32_t rate, channels, object_type, bit_rate, quality, vbr;
    uint32_t bandwidth, frame_samples, delay, max_output, asc_size;
    uint8_t asc[64];
    uint8_t reserved[4];
} FaacFacts;

/* `f` holds the request and receives what FAAC settled on. */
faac_encoder *abbm_faac_open(FaacFacts *f, int32_t *code)
{
    faac_params p = { 0 };
    faac_encoder_info info = { .struct_size = sizeof(info) };
    faac_encoder *e = NULL;
    const uint8_t *asc = NULL;
    uint32_t size = 0;
    *code = faac_params_init(&p, sizeof(p));
    if (*code == FAAC_OK) {
        p.sample_rate = f->rate;
        p.channels = f->channels;
        p.object_type = f->object_type;
        p.bit_rate = f->bit_rate;
        p.quality = f->quality;
        p.rate_control = f->vbr ? FAAC_RC_VBR : FAAC_RC_ABR;
        p.input_format = FAAC_INPUT_FLOAT;
        p.stream_format = FAAC_STREAM_RAW;
        *code = faac_encoder_open(&p, &e);
    }
    if (*code == FAAC_OK)
        *code = faac_encoder_get_info(e, &info);
    if (*code == FAAC_OK)
        *code = faac_encoder_asc(e, &asc, &size);
    if (*code == FAAC_OK && (size > sizeof(f->asc) || info.stream_format != FAAC_STREAM_RAW))
        *code = FAAC_ERR_INTERNAL;
    if (*code != FAAC_OK) {
        faac_encoder_close(&e);
        return NULL;
    }
    f->object_type = info.object_type;
    f->bit_rate = info.bit_rate;
    f->quality = info.quality;
    f->bandwidth = info.bandwidth;
    f->frame_samples = info.frame_samples;
    f->delay = info.encoder_delay;
    f->max_output = info.max_output_bytes;
    f->asc_size = size;
    if (asc)
        memcpy(f->asc, asc, size);
    return e;
}

void abbm_faac_close(faac_encoder *e)
{
    faac_encoder_close(&e);
}

/* The bytes written, or a negative status. No samples asks for the rest. */
int32_t abbm_faac_encode(faac_encoder *e, const float *in, size_t samples, uint8_t *out, size_t room)
{
    uint32_t written = 0;
    int code = faac_encoder_encode(e, in, samples, out, room, &written);
    return code == FAAC_OK ? (int32_t)written : code;
}

const char *abbm_faac_version(void)
{
    faac_library_info info = { .struct_size = sizeof(info) };
    return faac_get_library_info(&info) == FAAC_OK && info.version ? info.version : "unknown";
}

typedef struct FaadFacts {
    uint32_t rate, channels, mask, object_type, delay, frame_samples, max_output;
} FaadFacts;

typedef struct FaadUnit {
    uint32_t consumed, written, flags;
} FaadUnit;

_Static_assert(FAAD_FRAME_FORMAT_CHANGED == 1 && FAAD_FRAME_CONCEALED == 8 && FAAD_FRAME_DEGRADED == 16, "faad.blood");
_Static_assert(FAAC_OBJ_LC == 2 && FAAC_OBJ_HE_AAC_V1 == 5, "faac.blood");

/* An empty `asc` means the packets carry ADTS headers. */
faad_decoder *abbm_faad_open(const uint8_t *asc, size_t size, int32_t *code)
{
    faad_config c = { 0 };
    faad_decoder *d = NULL;
    *code = faad_config_init(&c, sizeof(c));
    if (*code == FAAD_OK) {
        c.stream_format = size ? FAAD_STREAM_RAW : FAAD_STREAM_ADTS;
        c.output_format = FAAD_OUTPUT_FLOAT;
        *code = faad_decoder_open(&c, size ? asc : NULL, size, &d);
    }
    return *code == FAAD_OK ? d : NULL;
}

void abbm_faad_close(faad_decoder *d)
{
    faad_decoder_close(&d);
}

int32_t abbm_faad_facts(faad_decoder *d, FaadFacts *f)
{
    faad_stream_info i = { .struct_size = sizeof(i) };
    int code = faad_decoder_get_info(d, &i);
    if (code == FAAD_OK)
        *f = (FaadFacts){ i.sample_rate, i.channels, i.channel_mask, i.object_type,
                          i.decoder_delay, i.frame_samples, i.max_output_bytes };
    return code;
}

/* Decodes one packet straight into floats. */
int32_t abbm_faad_decode(faad_decoder *d, const AVPacket *p, float *out, size_t room, FaadUnit *u)
{
    *u = (FaadUnit){ 0 };
    return faad_decode_frame(d, p->data, p->size, &u->consumed, out, room * sizeof(float), &u->written, &u->flags);
}

const char *abbm_faad_version(void)
{
    faad_library_info info = { .struct_size = sizeof(info) };
    return faad_get_library_info(&info) == FAAD_OK && info.version ? info.version : "unknown";
}
