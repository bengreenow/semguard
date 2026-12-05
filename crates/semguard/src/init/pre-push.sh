# Git sends one line per ref. A working-tree check cannot speak for another commit.
head=$(git rev-parse --verify HEAD) || exit 0
pushing_head=no
while read -r local_ref local_oid remote_ref remote_oid; do
    if [ "$local_oid" = "$head" ]; then pushing_head=yes; fi
done
[ "$pushing_head" = yes ] || exit 0
