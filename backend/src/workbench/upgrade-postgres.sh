# Runs as the postgres OS user with project writers stopped. Keep the dump
# private to this project's database volume. Never log row data or SQL errors
# from an existing database into the run history.
set -eu
umask 077
export PGUSER="$POSTGRES_USER"
cd /terran-db
test -f upgrade.psql
dir=/var/lib/postgresql/terran-backups
mkdir -p "$dir"
archive=$(mktemp -d "$dir/$(date -u +%Y%m%dT%H%M%SZ)-XXXXXX")
tmp=$(mktemp -d)
restored=
reference=
cleanup() {
    if test -n "$restored"; then dropdb "$restored" >/dev/null 2>&1 || :; fi
    if test -n "$reference"; then dropdb "$reference" >/dev/null 2>&1 || :; fi
    rm -rf "$tmp"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
schema() {
    pg_dump -s -O -x -d "$1" -f "$tmp/raw"
    sed -E '/^\\(un)?restrict /d' "$tmp/raw" > "$tmp/$1"
}
upgrade() {
    echo "Running the project driver on $2" >&3
    if ! psql -X -q -v ON_ERROR_STOP=1 -v VERBOSITY=sqlstate -d "$1" -f upgrade.psql 2>"$tmp/driver"; then
        # Only a SQLSTATE is safe to put into the persistent run report.
        sed -nE 's/^.*ERROR:  ([0-9A-Z]{5})$/Driver failed with SQLSTATE \1/p' "$tmp/driver" >&3
        exit 1
    fi
    echo "Comparing the schema on $2" >&3
    schema "$1"
    if ! cmp -s "$tmp/$1" "$tmp/$reference"; then
        echo 'Rechecking both schemas after a PostgreSQL round trip' >&3
        roundtrip_schema "$reference" "$tmp/$reference"
        roundtrip_schema "$1" "$tmp/$1"
    fi
    if ! cmp -s "$tmp/$1" "$tmp/$reference"; then
        # Report locations in the expected schema, never the differing DDL.
        echo 'Schema mismatch. Inspect the canonical schema at these dump lines.' >&3
        diff "$tmp/$reference" "$tmp/$1" | sed -nE 's/^@@ -([0-9]+)[^@]+@@.*/Canonical dump near line \1/p' | head -8 >&3
        exit 1
    fi
}

# Keep a fixed set of stage markers on stdout even when a client fails.
exec 3>&1
exec > /dev/null 2>&1
echo 'Backing up the project database' >&3
pg_dump -Fc -d "$POSTGRES_DB" -f "$archive/before.dump"
echo "Database backup in the Postgres volume   /   $archive/before.dump" >&3
echo 'Checking the backup and rehearsing the upgrade on a private copy' >&3
# Register a name for cleanup only after creating it successfully.
createdb "terran_restore_$$"
restored="terran_restore_$$"
pg_restore --exit-on-error -d "$restored" "$archive/before.dump"
echo 'Restored the backup. Building the canonical schema.' >&3
createdb "terran_expected_$$"
reference="terran_expected_$$"
for file in ./*.sql
do
    psql -X -q -v ON_ERROR_STOP=1 -d "$reference" -f "$file"
done
schema "$reference"
upgrade "$restored" 'the restored copy'
echo 'Rehearsal matched the canonical schema. Applying the reviewed upgrade.' >&3
upgrade "$POSTGRES_DB" 'the project database'
echo 'Verified the upgraded project database.' >&3
