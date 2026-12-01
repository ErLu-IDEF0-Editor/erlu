{ pkgs ? import <nixpkgs> {} }:

let
  source = builtins.fetchTarball {
    url = "https://github.com/ErLu-IDEF0-Editor/erlu/archive/refs/tags/v0.1.3.tar.gz";
    sha256 = "1xl70vh1kq63301gmp7yc9dp2bgr9cwps6bwlv3vh0km0kan59gs";
  };
in
import source { inherit pkgs; }
