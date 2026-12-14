# Runs inside the disposable PostgreSQL container before starting app clients.
# Keep fixtures and both installation paths separate from the app database.
set -eu
export PGUSER="$POSTGRES_USER"
cd /terran-db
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
        # Reopening an up-to-date project must leave its schema intact.
        for db in terran_upgrade terran_upgrade terran_fresh
        do
            psql -X -q -v ON_ERROR_STOP=1 -d "$db" -f upgrade.psql
        done
        set -- "$@" terran_upgrade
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
