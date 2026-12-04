#!/bin/sh
# Publishes the npm package in a directory to npm under a dist-tag, with
# provenance, after checking that it is @mathconv/mathconv at the
# expected version. A version that npm already has is skipped, since npm
# accepts a version number only once. With --dry-run, npm checks the
# package and the command without uploading anything.
#
# usage: npm-publish.sh <directory> <version> <dist-tag> [--dry-run]

set -eu

NAME=@mathconv/mathconv

usage() {
    echo "usage: $0 <directory> <version> <dist-tag> [--dry-run]" >&2
    exit 2
}

[ $# -eq 3 ] || [ $# -eq 4 ] || usage
directory=$1
version=$2
dist_tag=$3
dry_run=${4-}
case $dry_run in
    "" | --dry-run) ;;
    *) usage ;;
esac

set -- "$directory"/mathconv-mathconv-*.tgz
if [ $# -ne 1 ] || [ ! -f "$1" ]; then
    echo "::error::expected one npm package in $directory, found: $*"
    exit 1
fi
# npm reads a relative path without a leading `./`, such as
# `dist/package.tgz`, as a GitHub repository, so the path is absolute.
tarball=$(realpath "$1")

manifest=$(tar --extract --gzip --to-stdout --file "$tarball" package/package.json)
found="$(printf '%s' "$manifest" | jq --raw-output '.name + "@" + .version')"
if [ "$found" != "$NAME@$version" ]; then
    echo "::error::$tarball holds $found, expected $NAME@$version"
    exit 1
fi

published=$(npm view "$NAME@$version" version 2>/dev/null || true)
if [ "$published" = "$version" ]; then
    echo "::notice::$NAME $version is already on npm"
    exit 0
fi

# $dry_run is empty or one word, so it is left unquoted.
# shellcheck disable=SC2086
npm publish "$tarball" --tag "$dist_tag" --access public --provenance $dry_run
