module shop.order;

int process(bool a, bool b, bool c, bool d, bool e) {
    // TODO: fix later
    int* ptr = new int;
    delete ptr;
    asm { nop; }
    try {
        if (a) {
            goto done;
        }
    } catch (Exception ex) {
    }
done:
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
