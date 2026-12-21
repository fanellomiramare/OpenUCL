#!/usr/bin/env bash
# Prints the license texts of the crates compiled into the program for the given targets.
# Run it after the build, when their sources are in the cargo registry. PACKAGE names the
# program: openucl-cli unless set.
set -euo pipefail

echo "OpenUCL includes the libraries listed here, each with its own license."
echo "The licenses of the Rust standard library are in RUST-LIBRARY-LICENSES.html."

crates=$(for target in "$@"; do
  cargo tree --locked -p "${PACKAGE:-openucl-cli}" --target "$target" -e normal,no-proc-macro \
    --prefix none --no-dedupe --format '{p} {l}'
done | sort -u)

while read -r name version license; do
  case $name in openucl-*) continue ;; esac
  folder=$(echo "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$name-${version#v}")
  texts=$(find "$folder" -maxdepth 1 -type f \
    \( -iname '*license*' -o -iname 'copying*' -o -iname 'copyright*' -o -iname 'notice*' \) | sort)
  # Font licenses sit beside the fonts.
  fonts=$(find "$folder" -maxdepth 2 -path '*/fonts/*.txt' -type f | sort)
  printf '\n%s\n%s\n' "================================================================" \
    "$name $version - $license"
  if [ -z "$texts" ]; then
    # Some crates (egui, accesskit, objc2...) ship no license file: the standard text of the
    # license they declare, with the authors from their manifest.
    # A plain loop: macOS's bash 3.2 cannot parse a case inside $( ).
    standard=
    for id in MIT Apache-2.0 BSL-1.0; do
      case " $license " in *[\ \(]$id[\ \)]*) standard=$id; break ;; esac
    done
    if [ -z "$standard" ]; then
      echo "no license text for $name $version ($license)" >&2
      exit 1
    fi
    authors=$(sed -n 's/^authors = \[\(.*\)\]$/\1/p' "$folder/Cargo.toml" | tr -d '"')
    printf '\nCopyright (c) %s\n' "${authors:-the $name authors}"
    printf '\n--- %s (standard text; the crate ships none) ---\n\n' "$standard"
    cat "$(dirname "$0")/licenses/$standard.txt"
  fi
  while read -r text; do
    [ -n "$text" ] || continue
    printf '\n--- %s ---\n\n' "$(basename "$text")"
    cat "$text"
  done <<< "$(printf '%s\n%s' "$texts" "$fonts")"
done <<< "$crates"

# The Linux programs also contain the C library musl, which is not a crate.
case "$*" in *-musl*) cat <<'MUSL'

================================================================
musl libc - MIT

Parts of musl have other permissive licenses and copyright holders, listed in
https://git.musl-libc.org/cgit/musl/tree/COPYRIGHT

Copyright © 2005-2020 Rich Felker, et al.

Permission is hereby granted, free of charge, to any person obtaining
a copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to
the following conditions:

The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
MUSL
;; esac
