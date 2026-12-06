#!/bin/sh
# Records the catalog preview, asciiverse/grid-prix.cast: 100x30,
# `grid-prix --demo --seed 4` (six computer drivers on Margin Run), the whole
# track shown with Tab for a stretch, through the flag to the results.
# The full run is about 95 s; the last 55 s are kept with hub's casttrim.
# Runs asciinema in a detached tmux pane, so nothing from this terminal
# gets in; a throwaway HOME and state folder keep the log out of the way.
#
#   cargo build --release && asciiverse/record-preview.sh
set -eu
cd "$(dirname "$0")/.."
out=asciiverse/grid-prix.cast
tmp=$(mktemp -d)
trap 'tmux -L gridprix-rec kill-server 2>/dev/null || true; rm -rf "$tmp"' EXIT
rm -f "$out"
tmux -L gridprix-rec new-session -d -s rec -x 100 -y 30 \
  "env -i PATH=$PWD/target/release:/usr/bin:/bin:/snap/bin HOME=$tmp XDG_STATE_HOME=$tmp/state USER=player LOGNAME=player \
     TERM=xterm-256color COLORTERM=truecolor LANG=C.UTF-8 \
   asciinema rec --window-size 100x30 --idle-time-limit 2 \
     --capture-env TERM,COLORTERM,LANG --title 'Grid Prix' \
     --command 'grid-prix --demo --seed 4 --mute' $tmp/full.cast"
sleep 54
tmux -L gridprix-rec send-keys -t rec Tab
sleep 17
tmux -L gridprix-rec send-keys -t rec Tab
# wait for the results, show them a few seconds, then leave
i=0
while [ $i -lt 60 ] && ! tmux -L gridprix-rec capture-pane -p -t rec | grep -q 'CHEQUERED'; do sleep 1; i=$((i + 1)); done
sleep 5
tmux -L gridprix-rec send-keys -t rec q
sleep 2
end=$(python3 -c "
import json,sys
t=0
for i,l in enumerate(open('$tmp/full.cast')):
    if i==0: continue
    e=json.loads(l); t+=e[0]
print(t)")
start=$(python3 -c "print(max(0.0, $end - 55))")
python3 ../hub/tools/casttrim.py "$tmp/full.cast" "$out" "$start" "$end"
ls -la "$out"
