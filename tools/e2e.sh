#!/usr/bin/env bash
# In-game check for Just Enough Breeding slice 2 (flat SDK package, pin ee172b7):
# the first real tab switch on one panel — Taming tab 0 + Breeding tab 1, with
# the 26 vanilla breeding recipes carried from the jar.
#
# Evidence form (gate-stated): parsed, not pixels. The carried taming and
# breeding data load as `justenoughbreeding:taming` and
# `justenoughbreeding:breeding`; the readout command
# `/justenoughbreeding taming [kind]` (player chat, because native commands
# bypass `ctl command`) reports the parsed page, and every assertion below
# parses it. Frames of both tab pages are taken in the same default e2e leg and
# read-opened by the agent; they are corroboration only, never the assertion.
#
# Legs (The End, offscreen, seeded scratch world; creative for command
# permission, switched to survival so the inventory is a container screen):
#   0. no container screen: taming recipes=3, wolf=minecraft:bone,
#      cow=minecraft:wheat (resolved from minecraft:cow_food), panel=none;
#      breeding kind: recipes=26, first=minecraft:armadillo.
#   1. differential: an unknown recipe type gives recipes=0 and panel=none.
#   2. panel + tab switch: open the inventory; Taming tabs=2 active=0 views=3
#      first=minecraft:cat; `ctl ui` lists two "<item> tab" widgets; click the
#      Breeding tab -> panel=Breeding tabs=2 active=1 views=26
#      first=minecraft:armadillo; click the Taming tab back -> Taming line
#      restored (differential). Screenshots of both pages in this same leg.
# SELFTEST=1 inverts cow food (minecraft:wheat -> minecraft:stick) with the
# exact marker `(selftest, must fail)` and exits 1.
#
# GAME must be a launcher native build carrying this package; CTL defaults to
# the shared pin pair's ctl.
set -uo pipefail
trap 'echo "EXIT:$?"' EXIT

CLONE=${CLONE:-$PWD}
CTL=${CTL:-$CLONE/ports/_shared/bin/horizon-ee172b7/horizon-ctl}
GAME=${GAME:-}
RES=${RES:-${HORIZON_RES:-/home/adlf/Desktop/horizon/.local/horizon-client/26.4.1}}
SOCK=${SOCK:-/tmp/opencode/justenoughbreeding-e2e.sock}
SELFTEST=${SELFTEST:-0}
SHOT_DIR=${SHOT_DIR:-/tmp/opencode/justenoughbreeding-shots}
WORLD=JEBrE2E

fail() { echo "FAIL: $*" >&2; exit 1; }
say() { echo "== $* =="; }

command -v jq >/dev/null || fail "missing jq (every assertion parses a ctl reply)"
[ -x "$CTL" ] || fail "missing horizon-ctl: $CTL"
[ -n "$GAME" ] && [ -x "$GAME" ] || fail "set GAME to a native build carrying ports/justenoughbreeding"
[ -d "$RES/assets" ] || fail "missing prepared resources: $RES"

SCRATCH=$(mktemp -d "${E2E_TMP:-/tmp/opencode}"/justenoughbreeding-home.XXXXXX)
export HORIZON_HOME=$SCRATCH/game
export HORIZON_LAUNCHER_HOME=$SCRATCH/launcher
export XDG_DATA_HOME=$SCRATCH/data
export XDG_CONFIG_HOME=$SCRATCH/config
export HORIZON_NO_AUDIO=1
mkdir -p "$SCRATCH/game" "$(dirname "$SOCK")" "$SHOT_DIR"
rm -f "$SOCK"
cd "$SCRATCH"

ctl() { "$CTL" --socket "$SOCK" "$@"; }
field() { printf '%s\n' "$1" | grep -oE "(^| )$2=[^ ]*" | head -1 | cut -d= -f2-; }
panel() { printf '%s\n' "$1" | sed -n 's/.* panel=//p'; }

# The parsed readout line for a recipe type (default: the taming type).
readout() {
  local kind=${1:-}
  ctl chat "/justenoughbreeding taming${kind:+ $kind}" >/dev/null
  ctl wait 3 >/dev/null
  ctl messages 12 | jq -r '.chat[]' | grep -m1 -oE 'justenoughbreeding taming type=[^ ]+ .*' || true
}

say "launch offscreen seeded world (creative, then survival)"
ctl launch --game "$GAME" --world "$WORLD" --seed 20261105 --creative --offscreen --wait \
    --resources "$RES" >/dev/null || fail "launch failed"
ctl state | jq -c '{dimension, position: .player.position}' 2>/dev/null || true

ctl command "execute in minecraft:the_end run tp 100.5 72 0.5" >/dev/null
ctl wait 20 >/dev/null
DIM=$(ctl state | jq -r '.dimension')
echo "dimension after tp: $DIM"
PX=100
PZ=0
PY=$(ctl state | jq -r '.player.position[1] | floor')
FY=$((PY - 1))
ctl command "fill $((PX-12)) $FY $((PZ-12)) $((PX+12)) $FY $((PZ+12)) minecraft:end_stone" >/dev/null
ctl tp "$PX.5" "$((FY+1)).0" "$PZ.5" >/dev/null
ctl wait 10 >/dev/null
say "player at $PX $PY $PZ in $DIM"

say "leg 0 no screen: the taming and breeding pages parse"
LINE=$(readout)
echo "readout: $LINE"
[ -n "$LINE" ] || fail "readout command gave no parsed line (log: $(ctl messages 12 | jq -r '.chat[]' | tr '\n' '|'))"
[ "$(field "$LINE" recipes)" = 3 ] || fail "want recipes=3, got: $LINE"
[ "$(field "$LINE" entities)" = cat,parrot,wolf ] || fail "want entities=cat,parrot,wolf, got: $LINE"
[ "$(field "$LINE" refused)" = 0 ] || fail "want refused=0, got: $LINE"
[ "$(field "$LINE" wolf)" = minecraft:bone ] || fail "wolf taming items: want minecraft:bone, got $(field "$LINE" wolf)"
EXPECT_COW=minecraft:wheat
[ "$SELFTEST" = 1 ] && EXPECT_COW=minecraft:stick
[ "$(field "$LINE" cow)" = "$EXPECT_COW" ] \
  || fail "cow breeding food: want $EXPECT_COW, got $(field "$LINE" cow) (selftest, must fail) (SELFTEST=$SELFTEST)"
[ "$(panel "$LINE")" = none ] || fail "a panel page exists with no container screen open: $LINE"

BLINE=$(readout justenoughbreeding:breeding)
echo "readout: $BLINE"
[ "$(field "$BLINE" recipes)" = 26 ] || fail "breeding want recipes=26, got: $BLINE"
[ "$(field "$BLINE" first)" = minecraft:armadillo ] || fail "breeding want first=minecraft:armadillo, got: $BLINE"
[ "$(field "$BLINE" refused)" = 0 ] || fail "breeding want refused=0, got: $BLINE"
[ "$(panel "$BLINE")" = none ] || fail "breeding showed a panel with no screen: $BLINE"

say "leg 1 differential: an unknown recipe type is empty"
LINE2=$(readout justenoughbreeding:unknown)
echo "readout: $LINE2"
[ "$(field "$LINE2" recipes)" = 0 ] || fail "unknown type want recipes=0, got: $LINE2"
[ "$(panel "$LINE2")" = none ] || fail "unknown type showed a panel: $LINE2"

say "leg 2 panel: opening the inventory submits the two-tab Taming page"
ctl command "gamemode survival" >/dev/null
ctl wait 3 >/dev/null
ctl open-inventory >/dev/null || fail "ctl open-inventory failed"
ctl wait-for screen inventory --timeout 15 >/dev/null || fail "the inventory screen never opened"
ctl state | jq -c '{screen, menu}' 2>/dev/null || true
ctl wait 5 >/dev/null
LINE3=$(readout)
echo "readout: $LINE3"
[ "$(panel "$LINE3")" = "Taming tabs=2 active=0 views=3 first=minecraft:cat" ] \
  || fail "want panel 'Taming tabs=2 active=0 views=3 first=minecraft:cat', got: $(panel "$LINE3")"
tab_lines() {
  ctl ui | jq -r '.widgets[] | select(.kind == "tab") | [.label, ((.bounds[0] + .bounds[2]/2) | floor), ((.bounds[1] + .bounds[3]/2) | floor), .selected] | @tsv'
}
TABS=$(tab_lines)
echo "tab widgets (label, x, y, selected):"
printf '%s\n' "$TABS"
TAB_COUNT=$(printf '%s\n' "$TABS" | grep -c . || true)
[ "$TAB_COUNT" = 2 ] \
  || { ctl ui | jq -c '[.widgets[] | {id, label, kind, bounds, selected}]'; fail "want 2 tab widgets in ctl ui, got $TAB_COUNT"; }
TAMING_TAB=$(printf '%s\n' "$TABS" | awk -F'\t' '$4 == "true"' | head -1)
BREEDING_TAB=$(printf '%s\n' "$TABS" | awk -F'\t' '$4 == "false"' | head -1)
[ -n "$TAMING_TAB" ] && [ -n "$BREEDING_TAB" ] \
  || fail "want one selected (taming) and one unselected (breeding) tab, got: $TABS"
ctl screenshot "$SHOT_DIR/taming.png" >/dev/null || fail "taming screenshot failed"
ls -l "$SHOT_DIR/taming.png" 2>/dev/null || true

say "leg 3 tab switch: click the Breeding tab and read the new page"
BX=$(printf '%s\n' "$BREEDING_TAB" | cut -f2)
BY=$(printf '%s\n' "$BREEDING_TAB" | cut -f3)
ctl click-at "$BX" "$BY" >/dev/null || fail "ctl click-at $BX $BY (breeding tab) failed"
ctl wait 5 >/dev/null
LINE4=$(readout)
echo "readout: $LINE4"
[ "$(panel "$LINE4")" = "Breeding tabs=2 active=1 views=26 first=minecraft:armadillo" ] \
  || fail "want panel 'Breeding tabs=2 active=1 views=26 first=minecraft:armadillo', got: $(panel "$LINE4")"
TABS2=$(tab_lines)
echo "tab widgets after breeding click:"
printf '%s\n' "$TABS2"
[ "$(printf '%s\n' "$TABS2" | awk -F'\t' '$4 == "true"' | wc -l | tr -d ' ')" = 1 ] \
  || fail "want exactly one selected tab after the breeding click: $TABS2"
printf '%s\n' "$TABS2" | awk -F'\t' '$4 == "true"' | grep -q "$(printf '%s\n' "$BREEDING_TAB" | cut -f1)" \
  || fail "the clicked Breeding tab is not the selected tab: $TABS2"
ctl screenshot "$SHOT_DIR/breeding.png" >/dev/null || fail "breeding screenshot failed"
ls -l "$SHOT_DIR/breeding.png" 2>/dev/null || true

say "leg 4 differential: click the Taming tab back and restore the Taming line"
BACK_TAB=$(printf '%s\n' "$TABS2" | awk -F'\t' '$4 == "false"' | head -1)
[ -n "$BACK_TAB" ] || fail "want an unselected tab to click back: $TABS2"
TX=$(printf '%s\n' "$BACK_TAB" | cut -f2)
TY=$(printf '%s\n' "$BACK_TAB" | cut -f3)
ctl click-at "$TX" "$TY" >/dev/null || fail "ctl click-at $TX $TY (taming tab) failed"
ctl wait 5 >/dev/null
LINE5=$(readout)
echo "readout: $LINE5"
[ "$(panel "$LINE5")" = "Taming tabs=2 active=0 views=3 first=minecraft:cat" ] \
  || fail "want restored 'Taming tabs=2 active=0 views=3 first=minecraft:cat', got: $(panel "$LINE5")"
TABS3=$(tab_lines)
[ "$(printf '%s\n' "$TABS3" | awk -F'\t' '$4 == "true"' | cut -f1)" = "$(printf '%s\n' "$TAMING_TAB" | cut -f1)" ] \
  || fail "the Taming tab is not selected after clicking back: $TABS3"

ctl close >/dev/null 2>&1 || true
ctl quit >/dev/null 2>&1 || true
echo "PASS: taming=3 breeding=26 cow=$EXPECT_COW tabs=2 Taming<->Breeding switch verified"
exit 0
