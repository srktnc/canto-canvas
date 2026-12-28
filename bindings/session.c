#include "canto.h"
#include <stdio.h>
#include <string.h>
int main(void) {
    uint64_t session = canto_open_v2();
    if (!session) return 1;
    char line[4096];
    while (fgets(line, sizeof line, stdin)) {
        char *reply = canto_send_v2(session, (const uint8_t*)line, strlen(line));
        if (!reply) return 2;
        puts(reply);
        canto_free_v1(reply);
    }
    if (!canto_close_v2(session)) return 3;
    return canto_close_v2(session) ? 4 : 0;
}
