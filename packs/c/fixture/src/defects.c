#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void bad_malloc_strlen(const char *src) {
    char *dst = malloc(strlen(src));
    free(dst);
}

void good_malloc_strlen(const char *src) {
    char *dst = malloc(strlen(src) + 1);
    if (!dst) return;
    free(dst);
}

void bad_unchecked_alloc(void) {
    int *p = malloc(sizeof(int));
    *p = 42;
    free(p);
}

void good_unchecked_alloc(void) {
    int *p = malloc(sizeof(int));
    if (!p) return;
    *p = 42;
    free(p);
}

void *bad_realloc(void *buf, size_t n) {
    buf = realloc(buf, n);
    return buf;
}

void *good_realloc(void *buf, size_t n) {
    void *tmp = realloc(buf, n);
    if (!tmp) return buf;
    return tmp;
}

int bad_ctype(char ch) {
    return isalpha(ch);
}

int good_ctype(char ch) {
    return isalpha((unsigned char)ch);
}

void bad_format(const char *user_msg) {
    printf(user_msg);
}

void good_format(const char *user_msg) {
    printf("%s\n", user_msg);
}

void bad_memset_ptr(char *buf) {
    memset(buf, 0, sizeof(buf));
}

void good_memset_ptr(char *buf, size_t len) {
    memset(buf, 0, len);
}

int bad_switch(int code) {
    int out = 0;
    switch (code) {
        case 1:
            out = 10;
        case 2:
            out = 20;
            break;
        default:
            out = 30;
            break;
    }
    return out;
}

int good_switch(int code) {
    int out = 0;
    switch (code) {
        case 1:
            out = 10;
            /* fallthrough */
        case 2:
            out = 20;
            break;
        default:
            return 30;
    }
    return out;
}

void bad_vla(int count) {
    int scratch[count];
    scratch[0] = 1;
}

void good_fixed_array(void) {
    int scratch[64];
    scratch[0] = 1;
}
