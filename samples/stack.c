#include <stdio.h>
#include <stdlib.h>

__declspec(noinline) static int calculate(unsigned char *values) {
    volatile unsigned char work[617 * 1024];
    unsigned int result = 0;
    for (unsigned int i = 0; i < 617; ++i) {
        work[i * 1024] = (unsigned char)(i % 251);
    }
    for (unsigned int i = 0; i < 617; ++i) {
        result += work[i * 1024];
    }
    if (values[0] != 22 || values[230 * 1024] != 91)
        return 1;
    printf("617 KiB workspace, sum %u\n", result);
    return result == 69305 ? 0 : 2;
}

int main(void) {
    unsigned char *data = malloc(231 * 1024);
    if (!data)
        return 3;
    data[0] = 22;
    data[230 * 1024] = 91;

    int status = calculate(data);
    if (data[0] != 22 || data[230 * 1024] != 91)
        status = 4;
    free(data);
    return status;
}
