/* What eidos's sdk files ask of a computer's C library, on a DS: their log
 * says nothing there, and the functions that read a mod's text are left out
 * by the linker. */
#ifndef KENON_HOST_H
#define KENON_HOST_H

#include <stddef.h>

typedef struct FILE FILE;
#define stderr ((FILE *)0)
#define fprintf(...) ((void)0)
int snprintf(char *s, size_t n, const char *format, ...);
FILE *fopen(const char *path, const char *mode);
char *fgets(char *s, int n, FILE *f);
int fclose(FILE *f);

#define getenv(name) ((char *)0)
#define atoi(s) 0
#define strtoul(s, end, base) 0ul
void *malloc(size_t n);
void *calloc(size_t n, size_t size);
void *realloc(void *p, size_t n);
void free(void *p);
long strtol(const char *s, char **end, int base);
double strtod(const char *s, char **end);

size_t strlen(const char *s);
int strcmp(const char *a, const char *b);
int strncmp(const char *a, const char *b, size_t n);
int memcmp(const void *a, const void *b, size_t n);
void *memcpy(void *to, const void *from, size_t n);
void *memmove(void *to, const void *from, size_t n);
void *memset(void *to, int v, size_t n);
void *memchr(const void *s, int c, size_t n);
char *strchr(const char *s, int c);

#endif
