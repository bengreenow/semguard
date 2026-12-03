#include <iostream>

using namespace std;

int charge(double amount) {
    // TODO: fix later
    int cents = (int)amount;
    int *buf = new int(cents);
    std::cout << *buf << "\n";
    try {
        if (cents < 0) {
            goto fail;
        }
    } catch (...) {
    }
    delete buf;
    return cents;
fail:
    delete buf;
    return 0;
}

int deeply_nested(bool a, bool b, bool c, bool d, bool e) {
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
