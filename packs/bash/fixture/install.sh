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
cd ..
for cfg in a.json b.json; do
  rm $cfg.bak
done
build=out
rm -rf $build/*
for g in *.txt; do
  rm $g
done
objdir=".git/objects"
cp pack.idx $objdir/pack
sudo chown root $OWNER_FILE
mkdir -p out && cd out
cd ../..
cd "../.."
mkdir -p dist && cd dist || exit 1
(cd vendor; make) && echo built
pushd src >/dev/null
popd >/dev/null
pushd -n lib
copy_all() {
  for kind in "" lf crlf; do
    out=mix_${kind}
    cp src $out.txt
  done
}
copy_one() {
  out=$1
  cp src $out.txt
}
part=0
part=$((part + 1))
rm chunk.$part
if [ "$answer" ]; then echo set; fi
if [ ! -f $CONFIG ]; then echo missing; fi
if [ ${#CONFIG} -gt 1 ]; then echo long; fi
status=$?
if [ $status -ne 0 ]; then echo failed; fi
stamp() {
  # shellcheck disable=SC2155
  # The date can't fail.
  local now=$(date +%s)
  echo "$now"
}
pick() {
  local -r first=$(head -n 1 list)
  local name=${1:-$(whoami)}
  echo "$first $name"
}
if [ $UID -eq 0 ]; then echo root; fi
if [ -z ${CI+x} ]; then echo local; fi
