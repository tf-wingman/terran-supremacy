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
if test -d migrations
then
    createdb terran_migrated
    for file in migrations/*.sql
    do
        psql -X -q -v ON_ERROR_STOP=1 -d terran_migrated -f "$file"
    done
    set -- terran_fresh terran_migrated
    for db in "$@"
    do
        pg_dump -s -O -x -d "$db" -f "/tmp/$db.raw"
        # PostgreSQL randomizes the psql restriction key for every dump.
        sed -E '/^\\(un)?restrict /d' "/tmp/$db.raw" > "/tmp/$db.sql"
    done
    diff -u /tmp/terran_fresh.sql /tmp/terran_migrated.sql
    echo 'Migration schema matches clean installation'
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
