{
  description = "Rust + Bevy development environment for the UOC engine workspace";

  # Mirror of cache.nixos.org; keep normal Nix signature verification.
  nixConfig.extra-substituters = ["https://mirrors.ustc.edu.cn/nix-channels/store"];

  inputs = {
    # Same nixpkgs mirror as the NixOS host configuration.
    nixpkgs.url = "git+https://git.nju.edu.cn/nix-mirror/nixpkgs.git?ref=nixos-unstable";

    # Bevy tracks recent Rust releases; use a matching, reproducible toolchain.
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = {
    nixpkgs,
    rust-overlay,
    ...
  }: let
    system = "x86_64-linux";
    pkgs = import nixpkgs {
      inherit system;
      overlays = [rust-overlay.overlays.default];
    };

    rustToolchain = pkgs.rust-bin.stable.latest.default.override {
      extensions = ["rust-src" "rust-analyzer" "rustfmt" "clippy"];
    };

    # The production overlay predates Rust 1.100. Keep its selection unchanged.
    proofPkgs = import nixpkgs {
      inherit system;
      overlays = [
        (import (builtins.fetchTarball {
          url = "https://codeload.github.com/oxalica/rust-overlay/tar.gz/3c1261f35bbe790053bfd44c4878ff968f70842e";
          sha256 = "sha256-INKS/ZtvjXLYYer6IiYuZWTOlThOO5mYU5YprZkA4jc=";
        }))
      ];
    };
    proofRust = proofPkgs.rust-bin.stable."1.100.0".minimal;
    craneliftRust = proofPkgs.rust-bin.selectLatestNightlyWith (toolchain:
      toolchain.default.override {
        extensions = ["rustfmt" "rustc-codegen-cranelift-preview"];
      });
    verus = pkgs.stdenv.mkDerivation rec {
      pname = "verus";
      version = "0.2026.11.29.f823b28";
      src = pkgs.fetchurl {
        url = "https://github.com/verus-lang/verus/releases/download/release/${version}/verus-${version}-x86-linux.zip";
        hash = "sha256-HLnsRrtoZ0pGaX8au1CyRx7ae9kWBMxfymFoIWeKyxY=";
      };
      nativeBuildInputs = [pkgs.unzip pkgs.autoPatchelfHook];
      buildInputs = [proofRust pkgs.stdenv.cc.cc.lib];
      dontStrip = true;
      installPhase = ''
        mkdir -p $out/libexec/verus $out/bin
        cp -a . $out/libexec/verus/
        for tool in cargo-verus verus; do
          ln -s $out/libexec/verus/$tool $out/bin/$tool
        done
      '';
    };

    # Bevy's Linux native build/runtime libraries (Wayland + X11 fallback).
    bevyLibs = with pkgs; [
      alsa-lib
      libudev-zero
      vulkan-loader
      libx11
      libxcursor
      libxi
      libxrandr
      libxkbcommon
      wayland
    ];

    # Serialize linker invocations only; Cargo retains its normal job count.
    queuedClang = pkgs.writeShellScript "uoc-queued-clang" ''
      dir="''${XDG_RUNTIME_DIR:-''${TMPDIR:-/tmp}/uoc-$UID}"
      mkdir -p -m 700 "$dir" || exit 1
      exec ${pkgs.util-linux}/bin/flock "$dir/uoc-link.lock" ${pkgs.clang}/bin/clang "$@"
    '';

    devShell = toolchain: extra:
      pkgs.mkShell ({
          packages = with pkgs; [
            toolchain
            clang
            rustPlatform.bindgenHook
            wild
            pkg-config
            (writeShellScriptBin "cargo-cn" ''
              exec ${toolchain}/bin/cargo --config 'source.crates-io.replace-with="rsproxy"' \
                --config 'source.rsproxy.registry="sparse+https://rsproxy.cn/index/"' "$@"
            '')
            vulkan-tools
            (python3.withPackages (ps: [ps.numpy ps.polars])) # asset conversion and checks
          ];

          buildInputs = bevyLibs;

          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath bevyLibs;
          RUST_BACKTRACE = "1";
          # Use the compiler driver for system libraries and Wild for ELF linking.
          CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER = "clang";
          CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-A warnings -C link-arg=-fuse-ld=wild";
          RUSTDOCFLAGS = "-A warnings";
          # Use cargo-cn for a mirror-backed registry; plain cargo keeps its offline cache.
        }
        // extra);
  in {
    formatter.${system} = pkgs.alejandra;

    devShells.${system} = {
      verus = pkgs.mkShell {
        packages = [verus proofRust pkgs.python3];
        VERUS_USE_RUSTUP = "0";
      };

      default = devShell rustToolchain {};
      queued = devShell rustToolchain {
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER = queuedClang;
      };
      cranelift = devShell craneliftRust {
        CARGO_UNSTABLE_CODEGEN_BACKEND = "true";
        CARGO_PROFILE_DEV_CODEGEN_BACKEND = "cranelift";
        CARGO_TARGET_DIR = "target/cranelift";
      };
    };
  };
}
