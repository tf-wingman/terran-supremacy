# pg_dump can print different parentheses for the same CHECK before and
# after pg_restore (e.g. BETWEEN combined with AND). Let PostgreSQL parse
# both definitions. Do not rewrite expressions or ignore any constraints.
roundtrip_schema() (
    set -eu
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    copy="terran_normalize_$$"
    pg_dump -Fc -s -O -x -d "$1" -f "$work/ddl"
    createdb "$copy"
    trap 'dropdb "$copy"; rm -rf "$work"' EXIT
    pg_restore --exit-on-error -O -x -d "$copy" "$work/ddl"
    pg_dump -s -O -x -d "$copy" -f "$work/raw"
    sed -E '/^\\(un)?restrict /d' "$work/raw" > "$2"
)
