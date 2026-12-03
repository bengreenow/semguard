#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void format_order(char *dst, const char *raw_id) {
    // TODO: fix later
    int id = atoi(raw_id);
    strcpy(dst, raw_id);
    printf("order %d\n", id);
    system("echo done");
    char *scratch = alloca(64);
    if (scratch == NULL) {
        goto fail;
    }
    return;
fail:
    return;
}

int deeply_nested(int a, int b, int c, int d, int e) {
    if (a) {
        if (b) {
            if (c) {
                if (d) {
                    if (e) {
                        return 1;
                    }
                }
            }
        }
    }
    return 0;
}
