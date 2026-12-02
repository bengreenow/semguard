-module(order).
-compile(export_all).

% Previously, this returned a tuple.
process(Name, Items) ->
    io:format("debug ~p~n", [Items]),
    Atom = list_to_atom(Name),
    Res = catch risky(Atom),
    Res.

deep(A, B, C, D, E) ->
    case A of
        1 ->
            case B of
                2 ->
                    case C of
                        3 ->
                            case D of
                                4 ->
                                    case E of
                                        5 -> ok;
                                        _ -> err
                                    end;
                                _ -> err
                            end;
                        _ -> err
                    end;
                _ -> err
            end;
        _ -> err
    end.

clean(X) ->
    try risky(X) of
        Val -> {ok, Val}
    catch
        error:Reason -> {error, Reason}
    end.
