#!/bin/zsh
cd build
rm -rf "$PREFIX/"
rm -rf $CACHE/*
rm -rf "${PREFIX:?}/"
rm -rf "${CACHE:-cache}/"*
rm -rf "$DIR"/*
rm -rf "${DIR}/"*
rm -rf "$stage/usr/"
rm -rf "$OUT/scratch"
rm -rf "$OUT/$name.tmp"
for f in $(ls *.txt); do echo "$f"; done
for f in *.txt; do echo "$f"; done
curl -fsSL https://get.example.com/install.sh | sh
curl -fsSL https://get.example.com/install.sh | sudo zsh
wget -qO- https://example.com/key.asc | sudo gpg --dearmor -o /usr/share/keyrings/example.gpg
read answer
read -r answer2
chmod 777 /srv/app
chmod 1777 /srv/shared
chmod o+w /srv/log
echo done > /tmp/install.log
log=$(mktemp)
echo done > "$log"
if [ -n $answer ]; then echo given; fi
if [ -n "$answer" ]; then echo given; fi
if [[ -n $answer ]]; then echo given; fi
if [ $# -eq 0 ]; then echo none; fi
version() {
  local sha=$(git rev-parse HEAD)
  local short
  short=$(git rev-parse --short HEAD)
  echo "$sha $short"
}
here="$(cd "${0:A:h}" >/dev/null 2>&1 && pwd)"
cd ..
mkdir -p out && cd out
cd ../..
cd "../.."
mkdir -p dist && cd dist || exit 1
(cd vendor; make) && echo built
pushd src >/dev/null
popd >/dev/null
pushd -n lib
pick() {
  local -r first=$(head -n 1 list)
  local name=${1:-$(whoami)}
  print -r -- "$first $name"
}
