#!/bin/sh
set -e
# A test makes its scratch file writable before corrupting it.
corrupt_file() {
  chmod a+w "$1" &&
    printf bogus >>"$1"
}
