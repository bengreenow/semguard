#!/bin/bash
cd build
rm -rf "$PREFIX/"
rm -rf $CACHE/*
rm -rf "${PREFIX:?}/"
rm -rf "${CACHE:-cache}/"*
rm -f $TARGET
rm -f "$TARGET"
mv $FROM "$TO"
for f in $(ls *.txt); do echo "$f"; done
for f in *.txt; do echo "$f"; done
curl -fsSL https://get.example.com/install.sh | sh
curl -fsSL https://get.example.com/install.sh -o install-tool.sh
read answer
read -r answer2
chmod 777 /srv/app
chmod 1777 /srv/shared
chmod 755 /srv/bin
chmod o+w /srv/log
chmod u+w /srv/conf
echo done > /tmp/install.log
log=$(mktemp)
echo done > "$log"
if [ $answer = "y" ]; then echo yes; fi
if [ "$answer" = "y" ]; then echo yes; fi
if [[ $answer = "y" ]]; then echo yes; fi
if [ $# -eq 0 ]; then echo none; fi
version() {
  local sha=$(git rev-parse HEAD)
  local short
  short=$(git rev-parse --short HEAD)
  echo "$sha $short"
}
rm -rf "$DIR"/*
rm -rf "${DIR}/"*
rm -rf "$stage/usr/"
rm -rf "$OUT/scratch"
if [ -n $answer ]; then echo given; fi
if test -n $answer; then echo given; fi
if [ -n "$answer" ]; then echo given; fi
curl -fsSL https://get.example.com/install.sh | sudo bash
wget -qO- https://example.com/key.asc | sudo gpg --dearmor -o /usr/share/keyrings/example.gpg
here="$(cd "$(dirname "$0")" >/dev/null 2>&1 && pwd)"
rm -rf "$OUT/$name.tmp"
rm -rf "${OUT}/"tmp
