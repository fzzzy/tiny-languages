/* ANSI C89 Quicksort with pointers & structs */
#include <stdio.h>

struct Stats {
    int swaps;
    int comparisons;
};

void swap(int *a, int *b, struct Stats *st) {
    int tmp;
    tmp = *a;
    *a = *b;
    *b = tmp;
    st->swaps++;
}

int partition(int *arr, int lo, int hi, struct Stats *st) {
    int pivot;
    int i;
    int j;

    pivot = arr[hi];
    i = lo - 1;
    for (j = lo; j < hi; j++) {
        st->comparisons++;
        if (arr[j] <= pivot) {
            i++;
            swap(&arr[i], &arr[j], st);
        }
    }
    swap(&arr[i + 1], &arr[hi], st);
    return i + 1;
}

void quicksort(int *arr, int lo, int hi, struct Stats *st) {
    int p;
    if (lo < hi) {
        p = partition(arr, lo, hi, st);
        quicksort(arr, lo, p - 1, st);
        quicksort(arr, p + 1, hi, st);
    }
}

int main(void) {
    int data[8] = { 42, 7, 19, 3, 99, 15, 1, 28 };
    struct Stats st;
    int i;

    st.swaps = 0;
    st.comparisons = 0;
    quicksort(data, 0, 7, &st);

    for (i = 0; i < 8; i++) {
        printf("%d ", data[i]);
    }
    printf("\ncomparisons=%d swaps=%d\n", st.comparisons, st.swaps);
    return 0;
}
