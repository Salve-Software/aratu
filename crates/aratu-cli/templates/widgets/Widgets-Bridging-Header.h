#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    const char *_Nonnull name;
    float width;
    float height;
    float pixelsPerPoint;
    float textScale;
    int64_t unixMillis;
    uint8_t size;
    bool isDark;
} AratuRequest;

typedef struct {
    const uint8_t *_Nonnull pixels;
    int32_t width;
    int32_t height;
    void *_Nonnull owner;
    void (*_Nonnull release)(void *_Nullable owner, const void *_Nonnull pixels, size_t length);
    const char *_Nonnull told;
} AratuDrawn;

typedef void (*AratuTaken)(void *_Nonnull context, const AratuDrawn *_Nonnull drawn);

void aratu_draw_widget(const AratuRequest *_Nonnull request, void *_Nonnull context,
                       AratuTaken _Nonnull taken);
