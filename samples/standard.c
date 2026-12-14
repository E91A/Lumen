#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc < 1 || !argv[0] || !strlen(argv[0]))
        return 2;
    int *values = calloc(12, sizeof *values);
    if (!values)
        return 3;
    int sum = 0;
    for (int i = 0; i < 12; ++i) {
        values[i] = (i + 1) * (i + 1);
        sum += values[i];
    }
    printf("%s computed a sum of %d\n", argv[0], sum);
    free(values);
    return sum == 650 ? 0 : 4;
}
