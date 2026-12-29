// macOS exposes flock(2) but has no flock(1). Only implement the inherited
// descriptor operations used by scripts/play. Closing this copy leaves the
// launcher's open file description (and its lock) alive.
#include <errno.h>
#include <stdlib.h>
#include <sys/file.h>
#include <unistd.h>

int main(int argc, char **argv) {
    int option, flags = LOCK_EX, retries = 0;
    while ((option = getopt(argc, argv, "nsuxw:")) != -1) {
        switch (option) {
            case 'n': flags |= LOCK_NB; break;
            case 's': flags = LOCK_SH; break;
            case 'u': flags = LOCK_UN; break;
            case 'x': flags = LOCK_EX; break;
            case 'w':
                flags |= LOCK_NB;
                retries = (int)(atof(optarg) * 100);
                break;
            default: return 2;
        }
    }
    if (optind + 1 != argc) return 2;
    int fd = atoi(argv[optind]);
    if (fd < 7 || fd > 9) return 2;
    while (flock(fd, flags) < 0) {
        if (errno == EINTR) continue;
        if (errno != EWOULDBLOCK || retries-- <= 0) return 1;
        usleep(10000);
    }
    return 0;
}
