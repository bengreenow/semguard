% ============ FAMILY ============
% TODO: fix later
% Refactored ancestry
% JIRA-42
% Note:
% Legacy facts
% Parent relation
% 🚀 ship it
% old_parent(a, b).
parent(alice, bob).

ancestor(X, Y) :-
    write(X),
    assertz(seen(X)),
    parent(X, Y),
    !.

abort_all :-
    halt.

loop_all(X) :-
    parent(X, _),
    fail.

long_pred(X) :-
    parent(X, n0),
    parent(X, n1),
    parent(X, n2),
    parent(X, n3),
    parent(X, n4),
    parent(X, n5),
    parent(X, n6),
    parent(X, n7),
    parent(X, n8),
    parent(X, n9),
    parent(X, n10),
    parent(X, n11),
    parent(X, n12),
    parent(X, n13),
    parent(X, n14),
    parent(X, n15),
    parent(X, n16),
    parent(X, n17),
    parent(X, n18),
    parent(X, n19),
    parent(X, n20),
    parent(X, n21),
    parent(X, n22),
    parent(X, n23),
    parent(X, n24),
    parent(X, n25),
    parent(X, n26),
    parent(X, n27),
    parent(X, n28),
    parent(X, n29),
    parent(X, n30),
    parent(X, n31),
    parent(X, n32),
    parent(X, n33),
    parent(X, n34),
    parent(X, n35),
    parent(X, n36),
    parent(X, n37),
    parent(X, n38),
    parent(X, n39),
    parent(X, n40),
    parent(X, n41),
    parent(X, end).
