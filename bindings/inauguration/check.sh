#!/usr/bin/env bash
# Run from the Inuit root. Only the window checks need an isolated X display.
set -euo pipefail
if [[ $# -gt 1 || ( $# -eq 1 && $1 != --headless ) ]]; then
  echo 'usage: check.sh [--headless]' >&2
  exit 2
fi
case ${CARGO_BUILD_JOBS:-} in [1-6]) ;; *) export CARGO_BUILD_JOBS=6 ;; esac
export INUIT_INAUGURATION=${INUIT_INAUGURATION:-required}
unset WAYLAND_DISPLAY
root=$PWD
renderer=$(cd "${CARGO_TARGET_DIR:-target}/debug" && pwd)/inuit
compiler=${IN_BIN:-in}
mkdir -p examples/studio/.build
work=$(mktemp -d "${renderer%/*}/check.XXXXXX")
probe="$root/examples/studio/.build/${work##*/}"
mkdir "$probe" || { rmdir "$work"; exit 1; }
trap 'if [[ -n ${pid:-} ]]; then kill "$pid" 2>/dev/null || :; fi; rm -rf "$work" "$probe"' EXIT
ln -s "$root/examples" "$work/examples"
build() {
  [[ $(df -Pk . | awk 'END {print $4}') -gt 20971520 ]] || exit 1
  "$compiler" build --path "$1" --out "$work/$2"
}
for app in window studio trails; do
  build "examples/$app/main.in" "$app"
  build "examples/$app/snapshot.in" "$app-snapshot"
done
build examples/trails/declared.in declared
cat > "$probe/probe.in" <<'IN'
import "../../../../bindings/inauguration/inuit.in";
fn view(state: Int) -> void { inuit_number("value", state); }
fn flags(state: Int) -> void {
  inuit_rows("items");
  inuit_row();
  inuit_flag("active", state != 1);
  inuit_row();
  inuit_flag("active", state == 1);
  inuit_end_rows();
  if state != 2 { inuit_flag("active", state == 1); }
}
fn invalid(state: Int) -> void {
  if state == 0 { inuit_row(); }
  if state == 1 { inuit_end_rows(); }
  if state == 2 { inuit_rows("items"); }
  if state == 3 { inuit_rows("items"); inuit_rows("nested"); inuit_end_rows(); }
  if state == 4 { inuit_rows("items"); inuit_text("label", "missing row"); inuit_end_rows(); }
  if state == 5 { inuit_flag_bit("active", 2); }
}
fn update(state: Int, event: String) -> Int { return state; }
fn missing() -> void { inuit_on("réservation", "absent"); }
fn wrong() -> void {
  inuit_on("réservation", "reserve");
  inuit_text_action("reserve", update);
}
fn duplicate() -> void {
  inuit_on_text("réservation", "reserve", "");
  inuit_text_action("reserve", update);
  inuit_text_action("reserve", update);
}
fn null_action() -> void { inuit_action("reserve", 0); }
fn main() -> Int {
  let path: String = "café.inui";
  if inuit_declared_window(path, 360, 240, 0, view, missing) != 1 { return 41; }
  if inuit_declared_window(path, 360, 240, 0, view, wrong) != 1 { return 42; }
  if inuit_declared_window(path, 360, 240, 0, view, duplicate) != 1 { return 43; }
  if inuit_declared_window(path, 360, 240, 0, view, null_action) != 1 { return 44; }
  let i = 0;
  while i < 6 {
    if inuit_snapshot(path, "bad.png", 360, 240, 1, i, invalid) != 1 { return 30 + i; }
    i = i + 1;
  }
  if inuit_window(path, 360, 240, 0, 0, update) != 1 { return 21; }
  if inuit_window(path, 360, 240, 0, view, 0) != 1 { return 22; }
  if inuit_snapshot(path, "bad.png", 360, 240, 1, 0, 0) != 1 { return 23; }
  if inuit_render_file("missing.inui", "{}", "bad.png", 360, 240, 1) != 1 { return 11; }
  if inuit_render_file(path, "[]", "bad.png", 360, 240, 1) != 1 { return 12; }
  if inuit_render_file(path, "{", "bad.png", 360, 240, 1) != 1 { return 13; }
  if inuit_render_file(path, "{}", "bad.png", 0, 240, 1) != 1 { return 14; }
  if inuit_snapshot("flags.inui", "off.png", 360, 160, 1, 0, flags) != 0 { return 51; }
  if inuit_snapshot("flags.inui", "on.png", 360, 160, 1, 1, flags) != 0 { return 52; }
  if inuit_snapshot("flags.inui", "absent.png", 360, 160, 1, 2, flags) != 0 { return 53; }
  return inuit_render_file(path, "{\"status\":\"Café · été\",\"action\":\"Réserver\"}", "café.png", 360, 240, 2);
}
IN
build "$probe/probe.in" probe
cd "$work"
cp examples/studio/studio.inui café.inui
cat > flags.inui <<'INUI'
div flex flex-col
  if {active == false}
    p "Off"
  if {active == true}
    p "On"
  for item in {items}
    if {item.active == true}
      p "Selected"
    if {item.active == false}
      p "Unselected"
INUI
timeout 10 ./probe 2>probe.log || { cat probe.log; exit 1; }
cat probe.log
grep -qx 'inuit: invalid flag bit' probe.log
test "$(grep -cx 'inuit: null window callback' probe.log)" = 2
grep -qx 'inuit: null snapshot callback' probe.log
grep -qx 'inuit: null action' probe.log
if [[ $INUIT_INAUGURATION != off ]]; then
  grep -Fxq 'inuit: missing handler binding or export for event `réservation`' probe.log
  grep -Fxq 'inuit: handler signature mismatch for event `réservation`' probe.log
  grep -Fxq 'inuit: duplicate handler binding or export for event `réservation`' probe.log
fi
test ! -e bad.png
./window-snapshot
./studio-snapshot
./trails-snapshot
reference() {
  printf '%s' "$1" > context.json
  "$renderer" render "$2" --context context.json --font examples/fonts/Geist-Regular.ttf \
    --width 360 --height "$3" --scale "$4" --snap "$5.png" --tree "$5.json"
  jq -e '.warnings == []' "$5.json" >/dev/null
}
reference '{"active":false,"items":[{"active":true},{"active":false}]}' flags.inui 160 1 false
reference '{"active":true,"items":[{"active":false},{"active":true}]}' flags.inui 160 1 true
reference '{"items":[{"active":true},{"active":false}]}' flags.inui 160 1 missing
cmp off.png false.png
cmp on.png true.png
cmp absent.png missing.png
if cmp -s off.png absent.png || cmp -s off.png on.png; then exit 1; fi
for count in 10 17 24; do
  reference "{\"state\":$count}" examples/window/counter.inui 160 1 "$count"
done
reference '{"status":"One place left","action":"Reserve a place"}' examples/studio/studio.inui 240 1 free
reference '{"status":"Your place is booked","action":"Cancel booking"}' examples/studio/studio.inui 240 1 held
reference '{"status":"Café · été","action":"Réserver"}' café.inui 240 2 unicode
cmp counter.png 10.png
cmp open.png free.png
cmp booked.png held.png
cmp café.png unicode.png
walks='{"title":"Weekend walks","subtitle":"Choose Cedar Creek to move it down.","linkStatus":"Choose Ridge Loop to clear the list.","itemsTitle":"Trails","items":[{"id":17,"label":"Cedar Creek","tag":"3 km"},{"id":42,"label":"Ridge Loop","tag":"8 km"}],"log":[{"caption":"Trail list","json":"Two walks available"}]}'
template=examples/companion/CompanionScreen.inui
reference "$walks" "$template" 440 1 initial
reference "$(jq '.items |= reverse | .log[0].json = "Cedar Creek moved down"' <<< "$walks")" "$template" 440 1 reordered
reference "$(jq '.items = [] | .log[0].json = "No walks left"' <<< "$walks")" "$template" 440 1 cleared
cmp trails.png initial.png
cmp moved.png reordered.png
cmp empty.png cleared.png
grep -q 'réservation' free.json
grep -q 'Réserver' unicode.json
if cmp -s free.png held.png || cmp -s 10.png 17.png || cmp -s 17.png 24.png; then exit 1; fi
if [[ ${1:-} == --headless ]]; then exit 0; fi
clicks() {
  local app=$1 title=$2 y=$3 win expected first=yes
  shift 3
  "./$app" & pid=$!
  win=$(timeout 10 xdotool search --sync --onlyvisible --name "$title")
  for expected in "$@"; do
    if [[ $first == no ]]; then
      xdotool mousemove --window "$win" 180 "$y" click 1 mousemove --window "$win" 12 12
    fi
    first=no
    for attempt in {1..40}; do
      import -window "$win" actual.png
      if magick compare -metric AE actual.png "$expected.png" null: 2>/dev/null; then break; fi
      sleep .05
    done
    magick compare -metric AE actual.png "$expected.png" null:
    echo " $app: $expected"
  done
  kill "$pid"
  wait "$pid" || :
  unset pid
}
clicks window counter.inui 100 10 17 24
clicks studio studio.inui 190 free held free
# Click the same slot twice: choose:17 moves it, then choose:42 clears it.
clicks trails CompanionScreen.inui 155 initial reordered cleared
if [[ $INUIT_INAUGURATION == off ]]; then
  status=0
  timeout 10 ./declared 2>declared.log || status=$?
  test "$status" = 1
  grep -qx 'inuit: Inauguration handlers unavailable' declared.log
else
  clicks declared CompanionScreen.inui 155 initial reordered cleared
fi
