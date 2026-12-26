#!/usr/bin/env bash
# Sourced by play while holding the private cluster lock. Never administer the
# system cluster, even if this shell was inherited from another database project.
terran_pg_tool() {
    env -i HOME="$HOME" PATH="$PATH" LC_ALL=C "$@"
}

terran_start_database() {
    local data=$1/postgres socket major present
    major=$(terran_pg_tool pg_ctl --version | awk '{split($3, version, "."); print version[1]}')
    if [[ ! $major =~ ^[0-9]+$ ]] || (( major < 18 )); then
        echo 'Install PostgreSQL 18 or newer, or set TERRAN_DATABASE_URL.' >&2
        return 1
    fi
    if [[ -L $data || -L $data/PG_VERSION ]]; then
        echo 'The managed PostgreSQL directory cannot be a symlink.' >&2
        return 1
    fi
    if [[ ! -f $data/PG_VERSION ]]; then
        terran_pg_tool initdb -D "$data" --encoding=UTF8 --no-locale --no-instructions \
            --auth-local=peer --auth-host=reject --set=listen_addresses= \
            --set=unix_socket_permissions=0700 >/dev/null
    fi
    if [[ $(<"$data/PG_VERSION") != "$major" ]]; then
        echo "Use PostgreSQL $(<"$data/PG_VERSION") for the existing cluster at $data." >&2
        return 1
    fi

    # Unix socket names have a tight length limit. Use an owner-only directory
    # with a safe, short name independent of XDG_STATE_HOME or project names.
    if terran_pg_tool pg_ctl -s -D "$data" status >/dev/null; then
        socket=$(sed -n '5p' "$data/postmaster.pid")
        if [[ ! $socket =~ ^/tmp/terran-v2\.[A-Za-z0-9]{12}$ || ! -O $socket || -L $socket ]]; then
            echo "The cluster at $data is running outside the launcher." >&2
            return 1
        fi
    else
        terran_owned_socket=$(mktemp -d /tmp/terran-v2.XXXXXXXXXXXX)
        socket=$terran_owned_socket
        terran_pg_tool pg_ctl -s -w -D "$data" -l "$1/postgres.log" \
            -o "-h '' -p 5432 -k $socket" start
    fi
    present=$(terran_pg_tool psql -XwAtq -h "$socket" -p 5432 -d postgres \
        -v ON_ERROR_STOP=1 -c "SELECT 1 FROM pg_database WHERE datname='terran_supremacy'")
    if [[ $present != 1 ]]; then
        terran_pg_tool createdb -w -h "$socket" -p 5432 terran_supremacy
    fi
    # SQLx also takes defaults from the environment. Ensure its user and
    # connection settings match the private peer-authenticated cluster.
    unset "${!PG@}"
    export TERRAN_DATABASE_URL="postgresql:///terran_supremacy?host=$socket&port=5432&sslmode=disable"
}

terran_stop_database() {
    local data=$1/postgres
    [[ -n ${terran_owned_socket:-} ]] || return 0
    if [[ -f $data/postmaster.pid && $(sed -n '5p' "$data/postmaster.pid") == "$terran_owned_socket" ]]; then
        terran_pg_tool pg_ctl -s -w -D "$data" -m fast stop
    fi
    rmdir -- "$terran_owned_socket"
    terran_owned_socket=
}
