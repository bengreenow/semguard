{ pkgs, lib }:
let
  unusedVal = 42;
  badFetch = builtins.fetchTarball {
    url = "https://example.com/app.tar.gz";
  };
  goodFetch = pkgs.fetchurl {
    url = "https://example.com/app.tar.gz";
    hash = "sha256-realhashvalue1234567890=";
  };
  badFakeHash = lib.fakeHash;
  badEmptyLet = let in goodFetch;
  badEta = x: builtins.toString x;
in
{ inherit badFetch goodFetch badFakeHash badEmptyLet badEta; }
