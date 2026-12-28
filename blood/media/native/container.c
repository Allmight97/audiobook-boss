/* Files, streams, tags, chapters and packets. */
#include <libavutil/intreadwrite.h>

#include "shim.h"

/* At Info, FFmpeg prints an AAX checksum that can reveal an account's
 * activation bytes, so the level is lowered before any code can use it. */
__attribute__((constructor)) static void quiet(void)
{
    av_log_set_level(AV_LOG_WARNING);
}

typedef struct Blob {
    const uint8_t *data;
    uint64_t size;
} Blob;

static Blob blob(const uint8_t *data, int64_t size)
{
    Blob b = { data, data && size > 0 ? size : 0 };
    return b;
}

void abbm_blob_read(Blob from, uint8_t *to, size_t size)
{
    if (from.data && from.size)
        memcpy(to, from.data, FFMIN(size, from.size));
}

/* ---- Text ---- */

/* A NUL-terminated copy; the caller has refused text that holds a NUL. */
char *abbm_text(const uint8_t *data, size_t size)
{
    char *copy = av_malloc(size + 1);
    if (copy) {
        memcpy(copy, data, size);
        copy[size] = 0;
    }
    return copy;
}

int abbm_unpack(AVDictionary **dict, const uint8_t *tags, size_t size)
{
    const char *at = (const char *)tags, *end = at + size;
    while (at < end) {
        const char *value = at + strlen(at) + 1;
        int code = av_dict_set(dict, at, value, 0);
        if (code < 0)
            return code;
        at = value + strlen(value) + 1;
    }
    return 0;
}

uint64_t abbm_pack(const AVDictionary *dict, uint8_t *out, size_t room)
{
    const AVDictionaryEntry *e = NULL;
    uint64_t size = 0;
    while ((e = av_dict_iterate(dict, e))) {
        size_t key = strlen(e->key) + 1, value = strlen(e->value) + 1;
        if (size + key + value <= room) {
            memcpy(out + size, e->key, key);
            memcpy(out + size + key, e->value, value);
        }
        size += key + value;
    }
    return size;
}

/* An options dictionary holds secrets for AAX files, so its values are wiped. */
static void drop_options(AVDictionary **dict)
{
    const AVDictionaryEntry *e = NULL;
    while ((e = av_dict_iterate(*dict, e)))
        for (volatile char *c = e->value; *c; c++)
            *c = 0;
    av_dict_free(dict);
}

/* ---- Containers ---- */

typedef struct FileFacts {
    int64_t duration, bit_rate;
    uint32_t streams, chapters;
    int32_t best_audio, length_estimated, global_header, reserved;
} FileFacts;

typedef struct StreamFacts {
    int64_t duration, start_time, bit_rate;
    uint64_t mask;
    int32_t medium, codec, profile, sample_rate, channels, frame_size;
    int32_t initial_padding, width, height, format, disposition;
    int32_t tb_num, tb_den, keep_codec_tag;
} StreamFacts;

typedef struct ChapterFacts {
    int64_t id, start, end;
    int32_t tb_num, tb_den;
} ChapterFacts;

typedef struct IndexEntry {
    int64_t position, timestamp;
    int32_t size, discarded;
} IndexEntry;

AVFormatContext *abbm_input_open(const uint8_t *path, size_t path_size,
                                 const uint8_t *options, size_t options_size,
                                 uint8_t *unused, size_t unused_room, int32_t *code)
{
    AVFormatContext *ctx = NULL;
    AVDictionary *dict = NULL;
    char *url = abbm_text(path, path_size);
    *code = url ? abbm_unpack(&dict, options, options_size) : AVERROR(ENOMEM);
    if (*code >= 0)
        *code = avformat_open_input(&ctx, url, NULL, &dict);
    abbm_pack(dict, unused, unused_room);
    drop_options(&dict);
    av_free(url);
    return *code < 0 ? NULL : ctx;
}

void abbm_input_close(AVFormatContext *ctx)
{
    avformat_close_input(&ctx);
}

int32_t abbm_find_streams(AVFormatContext *ctx)
{
    return avformat_find_stream_info(ctx, NULL);
}

void abbm_file_facts(AVFormatContext *ctx, FileFacts *f)
{
    f->duration = ctx->duration;
    f->bit_rate = ctx->bit_rate;
    f->streams = ctx->nb_streams;
    f->chapters = ctx->nb_chapters;
    f->best_audio = av_find_best_stream(ctx, AVMEDIA_TYPE_AUDIO, -1, -1, NULL, 0);
    f->length_estimated = ctx->duration_estimation_method == AVFMT_DURATION_FROM_BITRATE;
    f->global_header = ctx->oformat && (ctx->oformat->flags & AVFMT_GLOBALHEADER);
}

const char *abbm_format_name(const AVFormatContext *ctx)
{
    return ctx->iformat ? ctx->iformat->name : ctx->oformat->name;
}

void abbm_stream_get(AVFormatContext *ctx, uint32_t index, StreamFacts *f)
{
    const AVStream *s = ctx->streams[index];
    const AVCodecParameters *p = s->codecpar;
    f->duration = s->duration;
    f->start_time = s->start_time;
    f->bit_rate = p->bit_rate;
    f->mask = p->ch_layout.order == AV_CHANNEL_ORDER_NATIVE ? p->ch_layout.u.mask : 0;
    f->medium = p->codec_type;
    f->codec = p->codec_id;
    f->profile = p->profile;
    f->sample_rate = p->sample_rate;
    f->channels = p->ch_layout.nb_channels;
    f->frame_size = p->frame_size;
    f->initial_padding = p->initial_padding;
    f->width = p->width;
    f->height = p->height;
    f->format = p->format;
    f->disposition = s->disposition;
    f->tb_num = s->time_base.num;
    f->tb_den = s->time_base.den;
    f->keep_codec_tag = 1;
}

void abbm_stream_set(AVFormatContext *ctx, uint32_t index, const StreamFacts *f)
{
    AVStream *s = ctx->streams[index];
    AVCodecParameters *p = s->codecpar;
    p->bit_rate = f->bit_rate;
    p->codec_type = f->medium;
    p->codec_id = f->codec;
    p->profile = f->profile;
    p->sample_rate = f->sample_rate;
    if (p->ch_layout.nb_channels != f->channels) {
        av_channel_layout_uninit(&p->ch_layout);
        av_channel_layout_default(&p->ch_layout, f->channels);
    }
    p->frame_size = f->frame_size;
    p->initial_padding = f->initial_padding;
    p->width = f->width;
    p->height = f->height;
    p->format = f->format;
    if (!f->keep_codec_tag)
        p->codec_tag = 0;
    s->disposition = f->disposition;
    s->time_base = (AVRational){ f->tb_num, f->tb_den };
}

Blob abbm_extradata(AVFormatContext *ctx, uint32_t index)
{
    const AVCodecParameters *p = ctx->streams[index]->codecpar;
    return blob(p->extradata, p->extradata_size);
}

Blob abbm_picture(AVFormatContext *ctx, uint32_t index)
{
    const AVStream *s = ctx->streams[index];
    if (!(s->disposition & AV_DISPOSITION_ATTACHED_PIC))
        return blob(NULL, 0);
    return blob(s->attached_pic.data, s->attached_pic.size);
}

int32_t abbm_extradata_set(AVFormatContext *ctx, uint32_t index, const uint8_t *data, size_t size)
{
    AVCodecParameters *p = ctx->streams[index]->codecpar;
    uint8_t *copy;
    if (size > INT_MAX - AV_INPUT_BUFFER_PADDING_SIZE)
        return AVERROR(EINVAL);
    copy = av_mallocz(size + AV_INPUT_BUFFER_PADDING_SIZE);
    if (!copy)
        return AVERROR(ENOMEM);
    memcpy(copy, data, size);
    av_freep(&p->extradata);
    p->extradata = copy;
    p->extradata_size = size;
    return 0;
}

static AVDictionary **tags_of(AVFormatContext *ctx, uint32_t owner, uint32_t index)
{
    switch (owner) {
    case 0: return &ctx->metadata;
    case 1: return &ctx->streams[index]->metadata;
    default: return &ctx->chapters[index]->metadata;
    }
}

uint64_t abbm_tags_read(AVFormatContext *ctx, uint32_t owner, uint32_t index, uint8_t *out, size_t room)
{
    return abbm_pack(*tags_of(ctx, owner, index), out, room);
}

/* `replace` drops the tags already there. */
int32_t abbm_tags_write(AVFormatContext *ctx, uint32_t owner, uint32_t index, uint32_t replace,
                        const uint8_t *tags, size_t size)
{
    AVDictionary **dict = tags_of(ctx, owner, index);
    if (replace)
        av_dict_free(dict);
    return abbm_unpack(dict, tags, size);
}

void abbm_chapter_get(AVFormatContext *ctx, uint32_t index, ChapterFacts *f)
{
    const AVChapter *c = ctx->chapters[index];
    f->id = c->id;
    f->start = c->start;
    f->end = c->end;
    f->tb_num = c->time_base.num;
    f->tb_den = c->time_base.den;
}

int32_t abbm_chapter_add(AVFormatContext *ctx, const ChapterFacts *f, const uint8_t *tags, size_t size)
{
    int count = ctx->nb_chapters;
    AVChapter *c = av_mallocz(sizeof(*c));
    int code = c ? abbm_unpack(&c->metadata, tags, size) : AVERROR(ENOMEM);
    if (code >= 0) {
        c->id = f->id;
        c->start = f->start;
        c->end = f->end;
        c->time_base = (AVRational){ f->tb_num, f->tb_den };
        code = av_dynarray_add_nofree(&ctx->chapters, &count, c);
    }
    if (code < 0) {
        if (c)
            av_dict_free(&c->metadata);
        av_free(c);
        return code;
    }
    ctx->nb_chapters = count;
    return 0;
}

uint32_t abbm_index_len(AVFormatContext *ctx, uint32_t index)
{
    return avformat_index_get_entries_count(ctx->streams[index]);
}

void abbm_index_read(AVFormatContext *ctx, uint32_t index, IndexEntry *out, size_t count)
{
    for (size_t i = 0; i < count; i++) {
        const AVIndexEntry *e = avformat_index_get_entry(ctx->streams[index], i);
        out[i] = e ? (IndexEntry){ e->pos, e->timestamp, e->size, e->flags & AVINDEX_DISCARD_FRAME }
                   : (IndexEntry){ -1, 0, 0, 0 };
    }
}

AVFormatContext *abbm_output_new(const uint8_t *path, size_t path_size,
                                 const uint8_t *muxer, size_t muxer_size, int32_t *code)
{
    AVFormatContext *ctx = NULL;
    char *url = abbm_text(path, path_size), *name = abbm_text(muxer, muxer_size);
    *code = url && name ? avformat_alloc_output_context2(&ctx, NULL, name, url) : AVERROR(ENOMEM);
    av_free(url);
    av_free(name);
    return *code < 0 ? NULL : ctx;
}

int32_t abbm_output_open(AVFormatContext *ctx)
{
    return avio_open(&ctx->pb, ctx->url, AVIO_FLAG_WRITE);
}

int32_t abbm_output_close(AVFormatContext *ctx)
{
    return avio_closep(&ctx->pb);
}

int32_t abbm_stream_new(AVFormatContext *ctx)
{
    const AVStream *s = avformat_new_stream(ctx, NULL);
    return s ? s->index : AVERROR(ENOMEM);
}

int32_t abbm_stream_copy(AVFormatContext *to, uint32_t index, AVFormatContext *from, uint32_t source)
{
    return avcodec_parameters_copy(to->streams[index]->codecpar, from->streams[source]->codecpar);
}

int32_t abbm_stream_describe(AVFormatContext *to, uint32_t index, const AVCodecContext *encoder)
{
    return avcodec_parameters_from_context(to->streams[index]->codecpar, encoder);
}

int32_t abbm_write_header(AVFormatContext *ctx, const uint8_t *options, size_t size,
                          uint8_t *unused, size_t unused_room)
{
    AVDictionary *dict = NULL;
    int code = abbm_unpack(&dict, options, size);
    if (code >= 0)
        code = avformat_write_header(ctx, &dict);
    abbm_pack(dict, unused, unused_room);
    av_dict_free(&dict);
    return code;
}

/* ---- Packets ---- */

typedef struct PacketFacts {
    int64_t pts, dts, duration, position;
    int32_t stream, size, flags;
    /* 0: no trim; 1: trim below; -1: side data of the wrong size. */
    int32_t trim;
    uint32_t skip_start, skip_end, reasons, side_data;
} PacketFacts;

void abbm_packet_get(const AVPacket *p, PacketFacts *f)
{
    size_t size = 0;
    const uint8_t *skip = av_packet_get_side_data(p, AV_PKT_DATA_SKIP_SAMPLES, &size);
    f->pts = p->pts;
    f->dts = p->dts;
    f->duration = p->duration;
    f->position = p->pos;
    f->stream = p->stream_index;
    f->size = p->size;
    f->flags = p->flags;
    f->side_data = p->side_data_elems;
    f->trim = !skip ? 0 : size == 10 ? 1 : -1;
    if (f->trim == 1) {
        f->skip_start = AV_RL32(skip);
        f->skip_end = AV_RL32(skip + 4);
        f->reasons = skip[8] | skip[9] << 8;
    } else {
        f->skip_start = f->skip_end = f->reasons = 0;
    }
}

/* Writes the times, position, stream and flags back; the trim as well if asked. */
int32_t abbm_packet_set(AVPacket *p, const PacketFacts *f, uint32_t with_trim)
{
    p->pts = f->pts;
    p->dts = f->dts;
    p->duration = f->duration;
    p->pos = f->position;
    p->stream_index = f->stream;
    p->flags = f->flags;
    if (with_trim) {
        uint8_t *skip = av_packet_new_side_data(p, AV_PKT_DATA_SKIP_SAMPLES, 10);
        if (!skip)
            return AVERROR(ENOMEM);
        AV_WL32(skip, f->skip_start);
        AV_WL32(skip + 4, f->skip_end);
        skip[8] = f->reasons;
        skip[9] = f->reasons >> 8;
    }
    return 0;
}

int32_t abbm_packet_fill(AVPacket *p, const uint8_t *data, size_t size)
{
    int code = size > INT_MAX ? AVERROR(EINVAL) : av_new_packet(p, size);
    if (code >= 0)
        memcpy(p->data, data, size);
    return code;
}

Blob abbm_packet_data(const AVPacket *p)
{
    return blob(p->data, p->size);
}

void abbm_packet_free(AVPacket *p)
{
    av_packet_free(&p);
}


/* The numbers Blood spells out in native.blood. */
_Static_assert(AV_CODEC_ID_AAC == 86018 && AV_CODEC_ID_MP3 == 86017 && AV_CODEC_ID_OPUS == 86076, "codec ids");
_Static_assert(AV_CODEC_ID_FLAC == 86028 && AV_CODEC_ID_MJPEG == 7 && AV_CODEC_ID_PNG == 61, "codec ids");
_Static_assert(AV_CODEC_ID_PCM_S16LE == 65536 && AV_CODEC_ID_PCM_S24LE == 65548 && AV_CODEC_ID_PCM_S32LE == 65544, "codec ids");
_Static_assert(AV_CODEC_ID_PCM_F32LE == 65557 && AV_CODEC_ID_PCM_F64LE == 65559, "codec ids");
_Static_assert(AVMEDIA_TYPE_VIDEO == 0 && AVMEDIA_TYPE_AUDIO == 1 && AVMEDIA_TYPE_DATA == 2 && AVMEDIA_TYPE_ATTACHMENT == 4, "media types");
_Static_assert(AV_PROFILE_AAC_MAIN == 0 && AV_PROFILE_AAC_LOW == 1 && AV_PROFILE_AAC_SSR == 2 && AV_PROFILE_AAC_LTP == 3, "profiles");
_Static_assert(AV_PROFILE_AAC_HE == 4 && AV_PROFILE_AAC_HE_V2 == 28 && AV_PROFILE_AAC_LD == 22, "profiles");
_Static_assert(AV_PROFILE_AAC_ELD == 38 && AV_PROFILE_AAC_USAC == 41, "profiles");
_Static_assert(AVERROR_EOF == -541478725 && AVERROR_INVALIDDATA == -1094995529, "errors");
_Static_assert(AV_DISPOSITION_ATTACHED_PIC == 1024 && AV_PKT_FLAG_KEY == 1 && AV_PKT_FLAG_DISCARD == 4, "flags");
_Static_assert(AV_PIX_FMT_YUVJ420P == 12 && AV_PIX_FMT_RGBA == 26, "picture formats");
_Static_assert(AV_SAMPLE_FMT_S16 == 1 && AV_SAMPLE_FMT_FLT == 3 && AV_SAMPLE_FMT_FLTP == 8, "sample formats");
