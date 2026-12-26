#ifndef CANTO_BRIDGE_H
#define CANTO_BRIDGE_H
#ifdef __cplusplus
extern "C" {
#endif
/* Pass a NUL-terminated UTF-8 JSON document. NULL indicates invalid encoding
   or a null argument. Free every non-null reply exactly once. */
char *canto_request_v1(const char *input);
void canto_free_v1(char *output);
#ifdef __cplusplus
}
#endif
#endif
