/* Schmale Brücke zu libjxl (BSD 3-Clause), geschrieben gegen deren öffentliche Header. */
#include <jxl/color_encoding.h>
#include <jxl/decode.h>
#include <jxl/encode.h>
#include <jxl/thread_parallel_runner.h>
#include <stdlib.h>
#include <string.h>

/* Kodiert ein 8-Bit-Bild mit 3 oder 4 Kanälen. Ergebnis mit knips_jxl_free freigeben.
   Rückgabe 0 = gelungen, sonst Nummer des Schritts; *code nennt den Fehler von libjxl. */
int knips_jxl_encode(const uint8_t *px, size_t len, uint32_t w, uint32_t h, int alpha, const uint8_t *icc, size_t icc_len, float distance, int64_t effort, size_t threads, uint8_t **out, size_t *out_len, int *code) {
    int step = 1; uint8_t *buf = NULL; JxlEncoder *e = JxlEncoderCreate(NULL); void *run = JxlThreadParallelRunnerCreate(NULL, threads);
    *out = NULL; *out_len = 0; *code = 0;
    if (!e || !run) goto end;
    const int lossless = distance <= 0.0f;
    step = 2; if (JxlEncoderSetParallelRunner(e, JxlThreadParallelRunner, run) != JXL_ENC_SUCCESS) goto end;
    JxlBasicInfo b; JxlEncoderInitBasicInfo(&b);
    b.xsize = w; b.ysize = h; b.bits_per_sample = 8; b.num_color_channels = 3; b.uses_original_profile = lossless ? JXL_TRUE : JXL_FALSE;
    if (alpha) { b.num_extra_channels = 1; b.alpha_bits = 8; }
    step = 3; if (JxlEncoderSetBasicInfo(e, &b) != JXL_ENC_SUCCESS) goto end;
    if (!icc_len || JxlEncoderSetICCProfile(e, icc, icc_len) != JXL_ENC_SUCCESS) {
        JxlColorEncoding c; memset(&c, 0, sizeof c); JxlColorEncodingSetToSRGB(&c, JXL_FALSE);
        step = 4; if (JxlEncoderSetColorEncoding(e, &c) != JXL_ENC_SUCCESS) goto end;
    }
    JxlEncoderFrameSettings *f = JxlEncoderFrameSettingsCreate(e, NULL);
    if (effort > 10) JxlEncoderAllowExpertOptions(e);
    step = 5; if (JxlEncoderFrameSettingsSetOption(f, JXL_ENC_FRAME_SETTING_EFFORT, effort) != JXL_ENC_SUCCESS) goto end;
    step = 6; if ((lossless ? JxlEncoderSetFrameLossless(f, JXL_TRUE) : JxlEncoderSetFrameDistance(f, distance)) != JXL_ENC_SUCCESS) goto end;
    if (!lossless && alpha) JxlEncoderSetExtraChannelDistance(f, 0, 0.0f);
    const JxlPixelFormat fmt = {alpha ? 4 : 3, JXL_TYPE_UINT8, JXL_NATIVE_ENDIAN, 0};
    step = 7; if (JxlEncoderAddImageFrame(f, &fmt, px, len) != JXL_ENC_SUCCESS) goto end;
    JxlEncoderCloseInput(e);
    size_t cap = (size_t)1 << 20, used = 0; step = 8; buf = malloc(cap); if (!buf) goto end;
    for (;;) {
        uint8_t *next = buf + used; size_t left = cap - used; const JxlEncoderStatus s = JxlEncoderProcessOutput(e, &next, &left); used = cap - left;
        if (s == JXL_ENC_SUCCESS) break;
        if (s != JXL_ENC_NEED_MORE_OUTPUT) goto end;
        uint8_t *more = realloc(buf, cap * 2); if (!more) goto end; buf = more; cap *= 2;
    }
    *out = buf; *out_len = used; buf = NULL; step = 0;
end:
    if (step && e) *code = (int)JxlEncoderGetError(e);
    free(buf); if (e) JxlEncoderDestroy(e); if (run) JxlThreadParallelRunnerDestroy(run);
    return step;
}

/* Liest ein Bild als RGBA mit 8 Bit samt Farbprofil. Rückgabe 0 = gelungen. */
int knips_jxl_decode(const uint8_t *d, size_t n, size_t threads, uint32_t *w, uint32_t *h, uint8_t **px, uint8_t **icc, size_t *icc_len) {
    int bad = 1; JxlDecoder *e = JxlDecoderCreate(NULL); void *run = JxlThreadParallelRunnerCreate(NULL, threads);
    *px = NULL; *icc = NULL; *icc_len = 0; *w = 0; *h = 0;
    if (!e || !run || JxlDecoderSetParallelRunner(e, JxlThreadParallelRunner, run) != JXL_DEC_SUCCESS) goto end;
    if (JxlDecoderSubscribeEvents(e, JXL_DEC_BASIC_INFO | JXL_DEC_COLOR_ENCODING | JXL_DEC_FULL_IMAGE) != JXL_DEC_SUCCESS || JxlDecoderSetInput(e, d, n) != JXL_DEC_SUCCESS) goto end;
    JxlDecoderCloseInput(e); const JxlPixelFormat fmt = {4, JXL_TYPE_UINT8, JXL_NATIVE_ENDIAN, 0};
    for (;;) {
        const JxlDecoderStatus s = JxlDecoderProcessInput(e);
        if (s == JXL_DEC_BASIC_INFO) { JxlBasicInfo b; if (JxlDecoderGetBasicInfo(e, &b) != JXL_DEC_SUCCESS) goto end; *w = b.xsize; *h = b.ysize; }
        else if (s == JXL_DEC_COLOR_ENCODING) {
            size_t k = 0; if (JxlDecoderGetICCProfileSize(e, JXL_COLOR_PROFILE_TARGET_DATA, &k) == JXL_DEC_SUCCESS && k && (*icc = malloc(k))) { if (JxlDecoderGetColorAsICCProfile(e, JXL_COLOR_PROFILE_TARGET_DATA, *icc, k) == JXL_DEC_SUCCESS) *icc_len = k; }
        } else if (s == JXL_DEC_NEED_IMAGE_OUT_BUFFER) {
            size_t k = 0; if (*px || JxlDecoderImageOutBufferSize(e, &fmt, &k) != JXL_DEC_SUCCESS || k != (size_t)*w * *h * 4 || !(*px = malloc(k)) || JxlDecoderSetImageOutBuffer(e, &fmt, *px, k) != JXL_DEC_SUCCESS) goto end;
        } else { bad = !((s == JXL_DEC_FULL_IMAGE || s == JXL_DEC_SUCCESS) && *px); goto end; }
    }
end:
    if (bad) { free(*px); free(*icc); *px = NULL; *icc = NULL; *icc_len = 0; }
    if (e) JxlDecoderDestroy(e); if (run) JxlThreadParallelRunnerDestroy(run);
    return bad;
}

void knips_jxl_free(uint8_t *p) { free(p); }
