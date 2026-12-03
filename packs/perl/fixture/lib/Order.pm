package Order;
use strict;
use warnings;

sub process {
    my ($a, $b, $c, $d, $e) = @_;
    # TODO: fix later
    print "debug\n";
    system("echo done");
    eval { 1 + 1 };
    if ($a) {
        if ($b) {
            if ($c) {
                if ($d) {
                    if ($e) {
                        goto DONE;
                    }
                }
            }
        }
    }
DONE:
    return 1;
}
1;
