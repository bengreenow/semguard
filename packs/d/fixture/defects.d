module defects;

__gshared int globalCounter = 0;

@trusted void badTrusted(int* p) {
    *p = 1;
}

// SAFETY: caller guarantees p points to a valid int.
@trusted void goodTrusted(int* p) {
    *p = 2;
}
