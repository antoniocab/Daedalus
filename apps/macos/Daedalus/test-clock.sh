#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
dir=$(mktemp -d /tmp/dd-clock.XXXXXXXX)
trap 'rm -rf "$dir"' EXIT
swiftc -D CLOCK_CHECKS -module-cache-path "$PWD/target/swift-cache" apps/macos/Daedalus/ClockProfile.swift apps/macos/Clock/main.swift apps/macos/Clock/Checks.swift -o "$dir/ClockCheck"
for check in --secure --stop --focus --unreadable --changed; do
    /usr/bin/timeout 6 "$dir/ClockCheck" --test-clock "$check"
done

mkdir "$dir/recovery" "$dir/manual"
(cd "$dir/recovery" && /usr/bin/timeout 6 "$dir/ClockCheck" --test-clock --format-stop)
(cd "$dir/recovery" && /usr/bin/timeout 6 "$dir/ClockCheck" --test-clock --format-restore)
(cd "$dir/manual" && /usr/bin/timeout 6 "$dir/ClockCheck" --test-clock --format-manual)
