# ============ PACKAGES ============
# TODO: fix later
# Refactored build inputs
# JIRA-42
# Note:
# Legacy channel
# Build package
# 🚀 ship it
let
  # old = 1;
  pkgs = import <nixpkgs> {};
  dbg = builtins.trace "debug" 1;
  meta = rec {
    a = 1;
    b = a;
  };
  deep = if true then (if true then (if true then (if true then (if true then (if true then 1 else 0) else 0) else 0) else 0) else 0) else 0;
  bad = abort "boom";
in
  with pkgs; [ dbg meta deep bad ]
