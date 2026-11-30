#!/bin/sh
# Install or update the default-feature netsu binary without Cargo or Homebrew.
set -eu

fail() {
  printf 'netsu installer: %s\n' "$*" >&2
  exit 1
}

hash_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    result=$(sha256sum < "$1") || return 1
  elif command -v shasum >/dev/null 2>&1; then
    result=$(shasum -a 256 < "$1") || return 1
  else
    fail "sha256sum or shasum is required"
  fi
  printf '%s\n' "${result%% *}"
}

is_hash() {
  case "$1" in
    ''|*[!0123456789abcdef]*) return 1 ;;
  esac
  [ "${#1}" -eq 64 ]
}

check_destination() {
  [ ! -L "$binary" ] || fail "refusing to replace symlink: $binary"
  [ ! -L "$record" ] || fail "refusing to replace symlink: $record"
  if [ -e "$binary" ]; then
    [ -f "$binary" ] && [ -f "$record" ] ||
      fail "refusing to replace a binary not installed by this script: $binary"
    current_hash=$(hash_file "$binary") || fail "cannot hash existing binary"
    recorded_hash=$(cat "$record") || fail "cannot read installer record"
    [ "$current_hash" = "$recorded_hash" ] ||
      fail "refusing to replace a binary modified outside this installer: $binary"
  elif [ -e "$record" ]; then
    fail "installer record exists without its binary: $record"
  fi
}

recover_pending() {
  [ ! -L "$pending" ] || fail "refusing symlink transaction record: $pending"
  [ -e "$pending" ] || return 0
  [ -f "$pending" ] || fail "invalid transaction record: $pending"
  [ "$(wc -l < "$pending")" -eq 1 ] || fail "invalid transaction record: $pending"
  IFS=' ' read -r previous_hash next_hash extra < "$pending" ||
    fail "invalid transaction record: $pending"
  if [ -n "$extra" ] || { [ "$previous_hash" != "-" ] && ! is_hash "$previous_hash"; } ||
    ! is_hash "$next_hash"; then
    fail "invalid transaction record: $pending"
  fi

  [ ! -L "$binary" ] || fail "refusing to replace symlink: $binary"
  [ ! -L "$record" ] || fail "refusing to replace symlink: $record"
  installed_hash=-
  saved_hash=-
  if [ -e "$binary" ]; then
    [ -f "$binary" ] || fail "invalid binary in pending transaction: $binary"
    installed_hash=$(hash_file "$binary") || fail "cannot hash existing binary"
  fi
  if [ -e "$record" ]; then
    [ -f "$record" ] || fail "invalid installer record: $record"
    saved_hash=$(cat "$record") || fail "cannot read installer record"
  fi
  if [ "$installed_hash" = "$previous_hash" ] && [ "$saved_hash" = "$previous_hash" ]; then
    : # Nothing was replaced; discard the uncommitted transaction.
  elif [ "$installed_hash" = "$next_hash" ] &&
    { [ "$saved_hash" = "$previous_hash" ] || [ "$saved_hash" = "$next_hash" ]; }; then
    if [ "$saved_hash" != "$next_hash" ]; then
      record_tmp=$(mktemp "$install_dir/.netsu-hash.XXXXXXXX") ||
        fail "could not stage installer record"
      printf '%s\n' "$next_hash" > "$record_tmp" || fail "could not stage installer record"
      mv -f "$record_tmp" "$record" || fail "could not recover installer record"
      record_tmp=
    fi
  else
    fail "pending transaction does not match the installed binary and record; refusing to overwrite"
  fi
  rm -f "$pending" || fail "could not clear pending transaction"
}

case "$(uname -s):$(uname -m)" in
  Darwin:arm64|Darwin:aarch64) target=aarch64-apple-darwin ;;
  Darwin:x86_64) target=x86_64-apple-darwin ;;
  Linux:arm64|Linux:aarch64) target=aarch64-unknown-linux-gnu ;;
  Linux:x86_64|Linux:amd64) target=x86_64-unknown-linux-gnu ;;
  *) fail "unsupported platform: $(uname -s) $(uname -m)" ;;
esac

[ -n "${HOME:-}" ] || fail "HOME must be set"
repository=https://github.com/HuakunShen/netsu
install_dir=$HOME/.local/bin
binary=$install_dir/netsu
record=$install_dir/.netsu-installer.sha256
pending=$install_dir/.netsu-installer.pending
lock=$install_dir/.netsu-installer.lock
archive=netsu-$target.tar.gz
checksum=netsu-$target.sha256

mkdir -p "$install_dir" || fail "could not create $install_dir"
mkdir "$lock" 2>/dev/null ||
  fail "another installer holds $lock; if it was interrupted, confirm no installer is running and remove the empty lock directory"
temp_dir=
binary_tmp=
record_tmp=
pending_tmp=
cleanup() {
  [ -z "$binary_tmp" ] || rm -f "$binary_tmp"
  [ -z "$record_tmp" ] || rm -f "$record_tmp"
  [ -z "$pending_tmp" ] || rm -f "$pending_tmp"
  [ -z "$temp_dir" ] || rm -rf "$temp_dir"
  rmdir "$lock" || printf 'netsu installer: could not remove lock %s\n' "$lock" >&2
}
trap cleanup 0
trap 'exit 1' HUP INT TERM

recover_pending
check_destination
latest=$(curl -fsSL --proto '=https' --proto-redir '=https' \
  -o /dev/null -w '%{url_effective}' "$repository/releases/latest") ||
  fail "could not resolve the latest release"
case "$latest" in
  "$repository"/releases/tag/v*) tag=${latest##*/} ;;
  *) fail "unexpected latest release URL: $latest" ;;
esac
printf '%s\n' "$tag" | LC_ALL=C grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' ||
  fail "unsupported release tag: $tag"

temp_dir=$(mktemp -d "${TMPDIR:-/tmp}/netsu-install.XXXXXXXX") ||
  fail "could not create temporary directory"
base=$repository/releases/download/$tag
curl -fsSL --proto '=https' --proto-redir '=https' \
  -o "$temp_dir/$archive" "$base/$archive" || fail "could not download $archive"
curl -fsSL --proto '=https' --proto-redir '=https' \
  -o "$temp_dir/$checksum" "$base/$checksum" || fail "could not download $checksum"

line_count=$(wc -l < "$temp_dir/$checksum")
[ "$line_count" -eq 1 ] || fail "invalid SHA-256 checksum file"
IFS=' ' read -r expected filename extra < "$temp_dir/$checksum" ||
  fail "invalid SHA-256 checksum file"
[ "$filename" = "$archive" ] && [ -z "$extra" ] ||
  fail "SHA-256 checksum does not name the expected archive"
case "$expected" in
  ''|*[!0123456789abcdef]*) fail "invalid SHA-256 checksum" ;;
esac
[ "${#expected}" -eq 64 ] || fail "invalid SHA-256 checksum"
actual=$(hash_file "$temp_dir/$archive") || fail "could not hash $archive"
[ "$actual" = "$expected" ] || fail "SHA-256 checksum mismatch for $archive"

tar -xOzf "$temp_dir/$archive" "netsu-$target/netsu" > "$temp_dir/netsu" ||
  fail "could not extract netsu from $archive"
[ -s "$temp_dir/netsu" ] || fail "archive contains an empty binary"
new_hash=$(hash_file "$temp_dir/netsu") || fail "could not hash extracted binary"

check_destination
binary_tmp=$(mktemp "$install_dir/.netsu-bin.XXXXXXXX") || fail "could not stage binary"
cp "$temp_dir/netsu" "$binary_tmp" || fail "could not stage binary"
chmod 755 "$binary_tmp" || fail "could not make binary executable"
if ! "$binary_tmp" --version > "$temp_dir/version" 2> "$temp_dir/run-error"; then
  cat "$temp_dir/run-error" >&2
  case "$target" in
    *-unknown-linux-gnu)
      fail "downloaded binary cannot run; check glibc and X11/XTest runtime libraries (Debian/Ubuntu: libx11-6 and libxtst6)"
      ;;
    *) fail "downloaded binary cannot run on this system" ;;
  esac
fi
record_tmp=$(mktemp "$install_dir/.netsu-hash.XXXXXXXX") || fail "could not stage installer record"
printf '%s\n' "$new_hash" > "$record_tmp" || fail "could not stage installer record"
check_destination
previous_hash=-
if [ -e "$binary" ]; then
  previous_hash=$(hash_file "$binary") || fail "cannot hash existing binary"
fi
pending_tmp=$(mktemp "$install_dir/.netsu-pending.XXXXXXXX") ||
  fail "could not stage transaction record"
printf '%s %s\n' "$previous_hash" "$new_hash" > "$pending_tmp" ||
  fail "could not stage transaction record"
[ ! -e "$pending" ] && [ ! -L "$pending" ] || fail "transaction record already exists: $pending"
mv -f "$pending_tmp" "$pending" || fail "could not save transaction record"
pending_tmp=
mv -f "$binary_tmp" "$binary" || fail "could not install binary"
binary_tmp=
mv -f "$record_tmp" "$record" || fail "could not save installer record"
record_tmp=
rm -f "$pending" || fail "could not clear pending transaction"

printf 'Installed netsu %s to %s\n' "$tag" "$binary"
case ":${PATH:-}:" in
  *":$install_dir:"*) ;;
  *) printf 'Add %s to your PATH to run netsu.\n' "$install_dir" ;;
esac
resolved=$(command -v netsu || :)
if [ -n "$resolved" ] && [ "$resolved" != "$binary" ]; then
  printf 'Note: PATH currently resolves netsu to %s; adjust PATH to use %s.\n' "$resolved" "$binary"
fi
