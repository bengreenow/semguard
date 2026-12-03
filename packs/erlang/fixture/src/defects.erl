-module(defects).
-export([bad_spawn/0, bad_try/0, bad_deser/1, good_deser/1, bad_if/1]).

bad_spawn() ->
    spawn(fun() -> ok end).

bad_try() ->
    try do_work()
    catch
        _:_ -> ok
    end.

do_work() -> ok.

bad_deser(Bin) ->
    erlang:binary_to_term(Bin).

good_deser(Bin) ->
    erlang:binary_to_term(Bin, [safe]).

bad_if(X) ->
    if
        X > 0 -> pos;
        true -> non_pos
    end.
