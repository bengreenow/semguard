-module(order_SUITE).
-export([timing_test/1]).

timing_test(_Config) ->
    timer:sleep(10),
    ok.
