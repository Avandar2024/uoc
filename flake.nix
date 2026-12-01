{
  description = "Rust + Bevy development environment for the UOC engine workspace";

  inputs = {
    # Same nixpkgs mirror as the NixOS host configuration.
    nixpkgs.url = "git+https://git.nju.edu.cn/nix-mirror/nixpkgs.git?ref=nixos-unstable";

    # Bevy tracks recent Rust releases; use a matching, reproducible toolchain.
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, rust-overlay, ... }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
      };

      rustToolchain = pkgs.rust-bin.stable.latest.default.override {
        extensions = [ "rust-src" "rust-analyzer" "rustfmt" "clippy" ];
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
    in
    {
      formatter.${system} = pkgs.alejandra;

      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [
          rustToolchain
          clang
          wild
          pkg-config
          vulkan-tools
          (python3.withPackages (ps: [ ps.numpy ps.polars ])) # asset conversion and checks
        ];

        buildInputs = bevyLibs;

        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath bevyLibs;
        RUST_BACKTRACE = "1";
        # Use the compiler driver for system libraries and Wild for ELF linking.
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER = "clang";
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-A warnings -C link-arg=-fuse-ld=wild";
        RUSTDOCFLAGS = "-A warnings";
      };
    };
}
