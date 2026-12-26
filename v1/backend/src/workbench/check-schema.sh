# Runs inside the disposable PostgreSQL container before starting app clients.
# Keep fixtures and both installation paths separate from the app database.
set -eu
export PGUSER="$POSTGRES_USER"
cd /terran-db

# Compare both data and schema on refusal. A failed setup, a syntax error
# or an upgrade that commits a change before raising must never pass.
snapshot() {
    pg_dump -O -x -d terran_reject -f /tmp/reject.raw
    sed -E '/^\\(un)?restrict /d' /tmp/reject.raw > "$1"
}
reject_upgrade() {
    reason=$(sed -n '1s/^-- [Ee]xpect: *//p' "$1")
    if test -z "$reason"; then
        echo "First line of $1 must be -- Expect: exact error message" >&2
        exit 1
    fi
    createdb terran_reject
    psql -X -q -v ON_ERROR_STOP=1 -d terran_reject -f "$first"
    psql -X -q -v ON_ERROR_STOP=1 -d terran_reject -f "$1"
    snapshot /tmp/before.sql
    status=0
    psql -X -q -v ON_ERROR_STOP=1 -d terran_reject -f upgrade.psql 2>/tmp/driver.err || status=$?
    sed -n 's/^psql:.*: ERROR:  //p' /tmp/driver.err > /tmp/reason
    if test "$status" != 3 || ! grep -Fxq -e "$reason" /tmp/reason; then
        echo "Expected upgrade error for $1: $reason" >&2
        cat /tmp/driver.err >&2
        exit 1
    fi
    snapshot /tmp/after.sql
    if ! cmp -s /tmp/before.sql /tmp/after.sql; then
        echo "Rejected upgrade changed the database for $1" >&2
        exit 1
    fi
    dropdb terran_reject
    echo "Verified refusal without changes / $1"
}

if ! test -f upgrade.psql && { test -f tests/upgrade.psql || test -d tests/reject; }; then
    echo 'Upgrade fixtures require backend/db/upgrade.psql.' >&2
    exit 1
fi
createdb terran_fresh
for file in ./*.sql
do
    psql -X -q -v ON_ERROR_STOP=1 -d terran_fresh -f "$file"
done
echo 'Canonical schema installed'

set -- terran_fresh
if test -f upgrade.psql && ! test -d migrations
then
    echo 'An upgrade driver needs a frozen first migration.' >&2
    exit 1
fi
if test -d migrations
then
    createdb terran_migrated
    first=
    for file in migrations/*.sql
    do
        first=${first:-$file}
        psql -X -q -v ON_ERROR_STOP=1 -d terran_migrated -f "$file"
    done
    set -- terran_fresh terran_migrated
    if test -f upgrade.psql
    then
        createdb terran_upgrade
        psql -X -q -v ON_ERROR_STOP=1 -d terran_upgrade -f "$first"
        # A plain SQL install can differ from a restored dump. Exercise
        # the same restore path as an upgrade before stopping a preview.
        createdb terran_restored
        pg_dump -Fc -d terran_upgrade -f /tmp/baseline.dump
        pg_restore --exit-on-error -d terran_restored /tmp/baseline.dump
        # Reopening an up-to-date project must leave its schema intact.
        for db in terran_upgrade terran_upgrade terran_fresh terran_restored
        do
            psql -X -q -v ON_ERROR_STOP=1 -d "$db" -f upgrade.psql
        done
        set -- "$@" terran_upgrade terran_restored
    fi
    for db in "$@"
    do
        pg_dump -s -O -x -d "$db" -f "/tmp/$db.raw"
        # PostgreSQL randomizes the psql restriction key for every dump.
        sed -E '/^\\(un)?restrict /d' "/tmp/$db.raw" > "/tmp/$db.sql"
    done
    diff -u /tmp/terran_fresh.sql /tmp/terran_migrated.sql
    echo 'Migration schema matches clean installation'
    if test -f upgrade.psql
    then
        diff -u /tmp/terran_fresh.sql /tmp/terran_upgrade.sql
        echo 'Upgrade from the baseline and repeat application match a fresh schema'
        roundtrip_schema terran_fresh /tmp/expected.sql
        roundtrip_schema terran_restored /tmp/rehearsal.sql
        diff -u /tmp/expected.sql /tmp/rehearsal.sql
        echo 'Upgrade on a restored baseline matches a fresh schema'
        if test -f tests/upgrade.psql; then
            createdb terran_fixture
            psql -X -q -v ON_ERROR_STOP=1 -d terran_fixture -f tests/upgrade.psql
            dropdb terran_fixture
            echo 'Verified tests/upgrade.psql'
        fi
        if test -d tests/reject; then
            for file in tests/reject/*.sql; do
                reject_upgrade "$file"
            done
        fi
    fi
fi
for db in "$@"
do
    for file in tests/*.sql
    do
        test -f "$file" || continue
        echo "$db / $file"
        psql -X -q -v ON_ERROR_STOP=1 -d "$db" -f "$file"
    done
    dropdb "$db"
done
