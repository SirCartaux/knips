/* Bilder aus einem PipeWire-Strom holen, den das Bildschirm-Portal freigegeben hat. Die Bibliothek wird erst bei Bedarf geladen. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <pipewire/pipewire.h>
#include <spa/param/video/format-utils.h>
#include <spa/param/video/type-info.h>
#include <spa/debug/types.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

#define FNS(X) X(pw_init) X(pw_thread_loop_new) X(pw_thread_loop_get_loop) X(pw_thread_loop_start) X(pw_thread_loop_stop) X(pw_thread_loop_lock) X(pw_thread_loop_unlock) X(pw_thread_loop_destroy) X(pw_context_new) X(pw_context_destroy) X(pw_context_connect_fd) X(pw_core_disconnect) X(pw_properties_new) X(pw_stream_new) X(pw_stream_add_listener) X(pw_stream_connect) X(pw_stream_update_params) X(pw_stream_dequeue_buffer) X(pw_stream_queue_buffer) X(pw_stream_destroy)
#define DECL(n) static __typeof__(n) *f_##n;
FNS(DECL)
static int load(void) {
    static void *l; if (l) return 0; void *h = dlopen("libpipewire-0.3.so.0", RTLD_NOW | RTLD_LOCAL); if (!h) return -1;
#define GET(n) if (!(f_##n = (__typeof__(f_##n))dlsym(h, #n))) return -1;
    FNS(GET) l = h; return 0;
}
struct strom { struct pw_thread_loop *loop; struct pw_context *ctx; struct pw_core *core; struct pw_stream *st; struct spa_hook hook; struct spa_video_info_raw fmt; int ready, dead, fresh; pthread_mutex_t m; uint8_t *px; size_t cap; int w, h; };

static void on_state(void *u, enum pw_stream_state old, enum pw_stream_state s, const char *err) { struct strom *t = u; (void)old; (void)err; if (s == PW_STREAM_STATE_ERROR || (s == PW_STREAM_STATE_UNCONNECTED && t->ready)) t->dead = 1; if (s == PW_STREAM_STATE_STREAMING) t->ready = 1; }
static void on_param(void *u, uint32_t id, const struct spa_pod *p) {
    struct strom *t = u; if (!p || id != SPA_PARAM_Format || spa_format_video_raw_parse(p, &t->fmt) < 0) return;
    uint8_t b[1024]; struct spa_pod_builder pb = SPA_POD_BUILDER_INIT(b, sizeof b); const struct spa_pod *o[2]; const int stride = SPA_ROUND_UP_N(t->fmt.size.width * 4, 4);
    o[0] = spa_pod_builder_add_object(&pb, SPA_TYPE_OBJECT_ParamBuffers, SPA_PARAM_Buffers, SPA_PARAM_BUFFERS_buffers, SPA_POD_CHOICE_RANGE_Int(4, 2, 8), SPA_PARAM_BUFFERS_blocks, SPA_POD_Int(1), SPA_PARAM_BUFFERS_size, SPA_POD_Int(stride * t->fmt.size.height), SPA_PARAM_BUFFERS_stride, SPA_POD_Int(stride), SPA_PARAM_BUFFERS_dataType, SPA_POD_CHOICE_FLAGS_Int((1 << SPA_DATA_MemPtr) | (1 << SPA_DATA_MemFd)));
    o[1] = spa_pod_builder_add_object(&pb, SPA_TYPE_OBJECT_ParamMeta, SPA_PARAM_Meta, SPA_PARAM_META_type, SPA_POD_Id(SPA_META_VideoCrop), SPA_PARAM_META_size, SPA_POD_Int(sizeof(struct spa_meta_region)));
    f_pw_stream_update_params(t->st, o, 2);
}
/* Den Bildspeicher selbst einblenden: Neuere PipeWire-Fassungen machen ihn nur lesbar, wenn der Desktop das ausdrücklich angibt, und nicht jeder tut es. */
struct karte { void *all; size_t len; const uint8_t *px; };
static void on_add(void *u, struct pw_buffer *b) {
    (void)u; struct spa_data *d = &b->buffer->datas[0]; b->user_data = NULL; if (b->buffer->n_datas < 1 || d->type != SPA_DATA_MemFd || d->fd < 0) return;
    const size_t in = d->mapoffset % (size_t)sysconf(_SC_PAGESIZE); struct karte *k = calloc(1, sizeof *k); if (!k) return; k->len = d->maxsize + in; k->all = mmap(NULL, k->len, PROT_READ, MAP_SHARED, (int)d->fd, (off_t)(d->mapoffset - in));
    if (k->all == MAP_FAILED) { free(k); return; } k->px = (const uint8_t *)k->all + in; b->user_data = k;
}
static void on_remove(void *u, struct pw_buffer *b) { (void)u; struct karte *k = b->user_data; if (k) { munmap(k->all, k->len); free(k); b->user_data = NULL; } }
static void on_process(void *u) {
    struct strom *t = u; struct pw_buffer *b = NULL, *n; while ((n = f_pw_stream_dequeue_buffer(t->st))) { if (b) f_pw_stream_queue_buffer(t->st, b); b = n; } if (!b) return;
    struct spa_data *d = &b->buffer->datas[0]; const struct karte *k = b->user_data; const uint8_t *s = k ? k->px : d->type == SPA_DATA_MemPtr ? d->data : NULL; if (!s || !d->chunk || d->chunk->size == 0 || (d->chunk->flags & SPA_CHUNK_FLAG_CORRUPTED)) goto end;
    int x = 0, y = 0, w = (int)t->fmt.size.width, h = (int)t->fmt.size.height; const int stride = d->chunk->stride ? d->chunk->stride : w * 4;
    struct spa_meta_region *c = spa_buffer_find_meta_data(b->buffer, SPA_META_VideoCrop, sizeof *c); if (c && spa_meta_region_is_valid(c)) { const int cx = c->region.position.x, cy = c->region.position.y, cw = (int)c->region.size.width, ch = (int)c->region.size.height; if (cx >= 0 && cy >= 0 && cw > 0 && ch > 0 && cx + cw <= w && cy + ch <= h) { x = cx; y = cy; w = cw; h = ch; } }
    if (stride < (x + w) * 4 || (size_t)d->chunk->offset + (size_t)stride * (size_t)(y + h - 1) + (size_t)(x + w) * 4 > d->maxsize) goto end;
    pthread_mutex_lock(&t->m); const size_t need = (size_t)w * h * 4; if (need > t->cap) { free(t->px); t->px = malloc(need); t->cap = t->px ? need : 0; }
    if (t->px) { const int rgb = t->fmt.format == SPA_VIDEO_FORMAT_RGBx || t->fmt.format == SPA_VIDEO_FORMAT_RGBA; for (int r = 0; r < h; r++) { const uint8_t *q = s + d->chunk->offset + (size_t)stride * (y + r) + (size_t)x * 4; uint8_t *o = t->px + (size_t)r * w * 4; if (rgb) for (int i = 0; i < w; i++, o += 4, q += 4) { o[0] = q[2]; o[1] = q[1]; o[2] = q[0]; o[3] = 255; } else memcpy(o, q, (size_t)w * 4); } t->w = w; t->h = h; t->fresh = 1; }
    pthread_mutex_unlock(&t->m);
end: f_pw_stream_queue_buffer(t->st, b);
}
static const struct pw_stream_events EV = { PW_VERSION_STREAM_EVENTS, .state_changed = on_state, .param_changed = on_param, .add_buffer = on_add, .remove_buffer = on_remove, .process = on_process };
void knips_pw_close(struct strom *t) { if (!t) return; if (t->loop) { f_pw_thread_loop_lock(t->loop); if (t->st) f_pw_stream_destroy(t->st); if (t->core) f_pw_core_disconnect(t->core); f_pw_thread_loop_unlock(t->loop); f_pw_thread_loop_stop(t->loop); if (t->ctx) f_pw_context_destroy(t->ctx); f_pw_thread_loop_destroy(t->loop); } free(t->px); pthread_mutex_destroy(&t->m); free(t); }
struct strom *knips_pw_open(int fd, uint32_t node, uint32_t fps) {
    if (load()) { close(fd); return NULL; } f_pw_init(NULL, NULL); struct strom *t = calloc(1, sizeof *t); if (!t) { close(fd); return NULL; } pthread_mutex_init(&t->m, NULL);
    t->loop = f_pw_thread_loop_new("knips", NULL); if (!t->loop) { close(fd); knips_pw_close(t); return NULL; } t->ctx = f_pw_context_new(f_pw_thread_loop_get_loop(t->loop), NULL, 0); if (!t->ctx || f_pw_thread_loop_start(t->loop) < 0) { close(fd); knips_pw_close(t); return NULL; }
    f_pw_thread_loop_lock(t->loop); int ok = 0; t->core = f_pw_context_connect_fd(t->ctx, fd, NULL, 0);
    if (t->core && (t->st = f_pw_stream_new(t->core, "Knips", f_pw_properties_new(PW_KEY_MEDIA_TYPE, "Video", PW_KEY_MEDIA_CATEGORY, "Capture", PW_KEY_MEDIA_ROLE, "Screen", NULL)))) {
        f_pw_stream_add_listener(t->st, &t->hook, &EV, t); uint8_t b[1024]; struct spa_pod_builder pb = SPA_POD_BUILDER_INIT(b, sizeof b); const struct spa_pod *p[1];
        p[0] = spa_pod_builder_add_object(&pb, SPA_TYPE_OBJECT_Format, SPA_PARAM_EnumFormat, SPA_FORMAT_mediaType, SPA_POD_Id(SPA_MEDIA_TYPE_video), SPA_FORMAT_mediaSubtype, SPA_POD_Id(SPA_MEDIA_SUBTYPE_raw), SPA_FORMAT_VIDEO_format, SPA_POD_CHOICE_ENUM_Id(5, SPA_VIDEO_FORMAT_BGRx, SPA_VIDEO_FORMAT_BGRx, SPA_VIDEO_FORMAT_BGRA, SPA_VIDEO_FORMAT_RGBx, SPA_VIDEO_FORMAT_RGBA), SPA_FORMAT_VIDEO_size, SPA_POD_CHOICE_RANGE_Rectangle(&SPA_RECTANGLE(1920, 1080), &SPA_RECTANGLE(1, 1), &SPA_RECTANGLE(16384, 16384)), SPA_FORMAT_VIDEO_framerate, SPA_POD_CHOICE_RANGE_Fraction(&SPA_FRACTION(fps, 1), &SPA_FRACTION(0, 1), &SPA_FRACTION(240, 1)));
        ok = f_pw_stream_connect(t->st, PW_DIRECTION_INPUT, node, PW_STREAM_FLAG_AUTOCONNECT, p, 1) >= 0;
    }
    f_pw_thread_loop_unlock(t->loop); if (!ok) { knips_pw_close(t); return NULL; } return t;
}
/* 1 = neues Bild, 0 = nichts Neues, -1 = Strom beendet. Tauscht nur Zeiger und Größe aus; kopiert in `to`, wenn es hineinpasst. */
int knips_pw_grab(struct strom *t, uint8_t *to, size_t cap, int *w, int *h) { if (t->dead) return -1; int r = 0; pthread_mutex_lock(&t->m); if (t->fresh) { *w = t->w; *h = t->h; const size_t n = (size_t)t->w * t->h * 4; if (n <= cap) { memcpy(to, t->px, n); t->fresh = 0; r = 1; } else r = 2; } pthread_mutex_unlock(&t->m); return r; }
