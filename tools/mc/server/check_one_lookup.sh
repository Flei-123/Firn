#!/bin/sh
# Item ids by name have one lookup (item/equip.fi item_named); a second copy makes this fail.
cd "$(dirname "$0")/../../.." || exit 1
copies=$(grep -rnE 'fn (item_named|item_id|id_of)\(srv' lib/mc/server | grep -vE '^lib/mc/server/item/(equip|disk)\.fi:')
if [ -n "$copies" ]; then
    echo "FAIL second item name lookup:"
    echo "$copies"
    exit 1
fi
echo "OK one item name lookup"
