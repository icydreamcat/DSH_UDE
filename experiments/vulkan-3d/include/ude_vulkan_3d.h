#pragma once
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct UdeVkImage {
    uint8_t* data;
    size_t len;
    uint32_t width;
    uint32_t height;
} UdeVkImage;

/* Create a persistent Vulkan context. Call once per project on first use. */
void* ude_vk_create(uint32_t width, uint32_t height);

/* Render Scene3d JSON with the persistent context. Returns 0 on success. */
int32_t ude_vk_render_scene(void* handle, const uint8_t* json, size_t json_len,
                            UdeVkImage* out);

void ude_vk_free_image(UdeVkImage* image);

/* Destroy the context. */
void ude_vk_destroy(void* handle);

#ifdef __cplusplus
}
#endif
