#ifndef CANTO_BRIDGE_H
#define CANTO_BRIDGE_H
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Pass a NUL-terminated UTF-8 JSON document. NULL indicates invalid encoding
   or a null argument. Free every non-null reply exactly once. */
char *canto_request_v1(const char *input);
void canto_free_v1(char *output);
/* Sessions are thread-local. Keep all calls on the creating thread.
   Send a UTF-8 JSON byte slice, at most 1 MiB. Free replies with canto_free_v1. */
uint64_t canto_open_v2(void);
char *canto_send_v2(uint64_t id, const uint8_t *input, size_t len);
bool canto_close_v2(uint64_t id);
#ifdef __cplusplus
}
#endif
#endif
