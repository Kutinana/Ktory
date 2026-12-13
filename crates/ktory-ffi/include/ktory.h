#ifndef KTORY_FFI_H
#define KTORY_FFI_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

/* Inputs are borrowed UTF-8 byte ranges for this call. Free each returned buffer
   once, after copying. code 0 is success, 1 an invalid request, 2 a caught panic. */
typedef struct {
    uint8_t *ptr;
    size_t len;
    int32_t code;
} KtoryBuffer;

KtoryBuffer ktory_version(void);
KtoryBuffer ktory_lint(const uint8_t *source, size_t len);
KtoryBuffer ktory_lint_project(const uint8_t *source, size_t len,
                              const uint8_t *declaration_files_json, size_t files_len);
/* Returns the editable managed AST as JSON. */
KtoryBuffer ktory_parse(const uint8_t *source, size_t len);
/* Returns a JSON uint32 handle. Zero is reserved. */
KtoryBuffer ktory_player_create(const uint8_t *source, size_t len);
KtoryBuffer ktory_player_create_project(const uint8_t *request, size_t len);
/* Optional navigation:false returns only titles, tagCheckDisabled and diagnostics. */
KtoryBuffer ktory_project_inspect(const uint8_t *request, size_t len);
KtoryBuffer ktory_player_destroy(uint32_t handle);
KtoryBuffer ktory_player_invoke(uint32_t handle, const uint8_t *request_json, size_t len);
/* phase 0 advances displays and the session. To run host callbacks between
   them, call phase 1 (displays), then phase 2 (session) with the same delta.
   An empty sample range skips decoding. An idle tick returns {NULL, 0, 0}. */
KtoryBuffer ktory_player_tick(uint32_t handle, double delta_seconds,
                            const uint8_t *clock_samples_json, size_t len, uint32_t phase);
KtoryBuffer ktory_player_debug_state(uint32_t handle);
void ktory_buffer_free(KtoryBuffer buffer);

#ifdef __cplusplus
}
#endif
#endif
