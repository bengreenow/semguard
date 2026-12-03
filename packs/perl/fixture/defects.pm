package Shop::Defects;

sub read_two_arg {
    my ($path) = @_;
    open(my $fh, $path);
    close($fh);
}

sub read_bareword {
    my ($path) = @_;
    open(FH, "<", $path);
    close(FH);
}

sub eval_string {
    my ($code) = @_;
    eval "$code";
}

sub eval_block_ok {
    my ($x) = @_;
    eval { return $x + 1; };
}

1;
