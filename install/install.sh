#!/bin/sh
# Installs Nawia on macOS and Linux:
#
#   curl -fsSL https://zorzalabs.github.io/nawia/install.sh | sh
#
# It downloads one program, checks that it arrived whole, and puts it in
# ~/.local/bin. It changes nothing else, and it needs no administrator. To
# remove Nawia again, delete that file.
#
#   NAWIA_VERSION      a version such as 1.0.0. The newest one by default.
#   NAWIA_INSTALL_DIR  the folder for the program. ~/.local/bin by default.
#   NAWIA_DOWNLOAD     another address to download from, for tests.

set -eu

say() {
  printf '%s\n' "$1"
}

fail() {
  printf 'error: %s\n' "$1" >&2
  if [ -n "${2:-}" ]; then printf '\nhelp: %s\n' "$2" >&2; fi
  exit 1
}

has() {
  command -v "$1" >/dev/null 2>&1
}

with_rust="with Rust installed, this builds Nawia on your computer:
      cargo install --git https://github.com/zorzalabs/nawia nawia"

# The name of the download for this computer.
target() {
  system=$(uname -s)
  machine=$(uname -m)
  case "$system" in
    Darwin)
      # A terminal that runs under Rosetta says x86_64 on Apple Silicon too.
      if [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
        machine=arm64
      fi
      system=apple-darwin
      ;;
    Linux) system=unknown-linux-gnu ;;
    MINGW* | MSYS* | CYGWIN*)
      fail "this script is for macOS and Linux" \
        "on Windows, open PowerShell and run
      irm https://zorzalabs.github.io/nawia/install.ps1 | iex"
      ;;
    *) fail "there is no ready-made Nawia for $system" "$with_rust" ;;
  esac
  case "$machine" in
    arm64 | aarch64) machine=aarch64 ;;
    x86_64 | amd64) machine=x86_64 ;;
    *) fail "there is no ready-made Nawia for a $machine processor" "$with_rust" ;;
  esac
  say "$machine-$system"
}

# download ADDRESS FILE
download() {
  if has curl; then
    # Without `--retry`: with it, the curl of macOS (8.14.1) says that all went
    # well after "404 not found".
    curl -fsSL -o "$2" "$1"
  elif has wget; then
    wget -q -O "$2" "$1"
  else
    fail "this script needs curl or wget to download Nawia" "install one of them and try again"
  fi
}

checksum() {
  if has sha256sum; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif has shasum; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    fail "this script needs sha256sum or shasum to check the download" "install one of them and try again"
  fi
}

# The line that puts the folder on the PATH, for the shell of this person.
path_help() {
  case "${SHELL:-}" in
    */fish) say "fish_add_path \"$1\"" ;;
    */zsh) say "echo 'export PATH=\"$1:\$PATH\"' >> ~/.zshrc && exec zsh" ;;
    */bash)
      # A new terminal on a Mac reads another file than one on Linux.
      if [ "$(uname -s)" = Darwin ]; then file='~/.bash_profile'; else file='~/.bashrc'; fi
      say "echo 'export PATH=\"$1:\$PATH\"' >> $file && exec bash -l"
      ;;
    *) say "export PATH=\"$1:\$PATH\"" ;;
  esac
}

# All of it is in a function that is called on the last line. If the download
# of this script itself is cut short, nothing runs.
main() {
  name="nawia-$(target)"
  if [ -n "${NAWIA_DOWNLOAD:-}" ]; then
    from=$NAWIA_DOWNLOAD
  elif [ -n "${NAWIA_VERSION:-}" ]; then
    from="https://github.com/zorzalabs/nawia/releases/download/v${NAWIA_VERSION#v}"
  else
    from=https://github.com/zorzalabs/nawia/releases/latest/download
  fi
  folder=${NAWIA_INSTALL_DIR:-$HOME/.local/bin}

  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' HUP INT TERM

  say "Downloading $name"
  for file in "$name.tar.gz" SHA256SUMS; do
    download "$from/$file" "$work/$file" ||
      fail "could not download $from/$file" \
        "check your connection and try again. If the file is not there, look at
      https://github.com/zorzalabs/nawia/releases
      or, $with_rust"
  done

  wanted=$(grep " [ *]\{0,1\}$name.tar.gz\$" "$work/SHA256SUMS" | cut -d ' ' -f 1)
  found=$(checksum "$work/$name.tar.gz")
  [ "$wanted" = "$found" ] ||
    fail "the download is damaged: its checksum is not the one of the release" "try again"

  tar -xzf "$work/$name.tar.gz" -C "$work"
  # Try it before it replaces one that works.
  version=$("$work/$name/nawia" --version) ||
    fail "the downloaded program doesn't start on this system" \
      "it needs macOS, or a Linux with glibc 2.35 or newer. On others,
      $with_rust"

  mkdir -p "$folder"
  # Under another name first, then in one step to the right one. A copy over a
  # program that is running would fail.
  cp "$work/$name/nawia" "$folder/.nawia.new"
  chmod 755 "$folder/.nawia.new"
  mv -f "$folder/.nawia.new" "$folder/nawia"
  say "Installed $version in $folder"
  say ""

  first=$(command -v nawia || true)
  if [ "$first" = "$folder/nawia" ]; then
    say "Try it:  nawia repl"
  elif [ -n "$first" ]; then
    say "Your terminal finds another Nawia first: $first"
    say "Delete that one, or run the new one as $folder/nawia"
  else
    say "Your terminal doesn't look in $folder yet. This changes that:"
    say ""
    say "  $(path_help "$folder")"
    say ""
    say "Then try it:  nawia repl"
  fi
}

main
