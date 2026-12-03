#import <Foundation/Foundation.h>

int processOrder(double raw, BOOL a, BOOL b, BOOL c, BOOL d, BOOL e) {
    // TODO: fix later
    int cents = (int)raw;
    NSLog(@"cents=%d", cents);
    @try {
        if (a) {
            if (b) {
                if (c) {
                    if (d) {
                        if (e) {
                            goto fail;
                        }
                    }
                }
            }
        }
    } @catch (NSException *ex) {
    }
    return cents;
fail:
    return 0;
}
