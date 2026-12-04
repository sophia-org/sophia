#!/bin/sh
set -eu

previous=
for argument do
    if [ "$previous" = --crate-name ]; then
        case " $SOPHIA_PGO_CRATES " in
            *" $argument "*)
                case "$SOPHIA_PGO_MODE" in
                    generate) exec "$@" "-Cprofile-generate=$SOPHIA_PGO_PATH" ;;
                    use) exec "$@" "-Cprofile-use=$SOPHIA_PGO_PATH" -Cllvm-args=-pgo-warn-missing-function ;;
                    control) ;;
                    *) exit 2 ;;
                esac ;;
        esac
        break
    fi
    previous=$argument
done
exec "$@"
