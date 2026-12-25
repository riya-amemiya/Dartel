#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

int main(void) {
    struct timespec now;
    clock_gettime(CLOCK_REALTIME, &now);
    char line[64];
    int size = snprintf(line, sizeof line, "program %lld%09ld\n", (long long)now.tv_sec, now.tv_nsec);
    const char *path = getenv("DARTEL_MARKS");
    if (path) {
        int file = open(path, O_WRONLY | O_APPEND);
        write(file, line, size);
        close(file);
    }
    write(1, "x\n", 2);
    return 0;
}
