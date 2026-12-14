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
    psql -X -q -v ON_ERROR_STOP=1 -d "$1" -f upgrade.psql
    schema "$1"
    cmp -s "$tmp/$1" "$tmp/$reference"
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
createdb "terran_expected_$$"
reference="terran_expected_$$"
for file in ./*.sql
do
    psql -X -q -v ON_ERROR_STOP=1 -d "$reference" -f "$file"
done
schema "$reference"
upgrade "$restored"
echo 'Rehearsal matched the canonical schema. Applying the reviewed upgrade.' >&3
upgrade "$POSTGRES_DB"
echo 'Verified the upgraded project database.' >&3
