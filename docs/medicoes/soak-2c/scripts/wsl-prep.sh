set -u
tr -d '\r' < /mnt/c/Users/USUARIO/taskbeat-soak-2c/base/scripts/soak-wsl-base.sh > ~/m2c/soak-wsl-base.sh
bash -n ~/m2c/soak-wsl-base.sh && echo sintaxe ok
sha256sum ~/m2c/soak-src/tools/soak-local.sh
ls -d ~/m2c/soak-out-base 2>&1
D=/mnt/c/Users/USUARIO/taskbeat-soak-2c/run-wsl/soak-out
[ -e $D ] || cp -r ~/m2c/soak-out $D
ls $D
# teste curto da base: sem som, sem player, pastas temporarias
T=$(mktemp -d); mkdir -p $T/config/taskbeat
printf 'version = 5\nlogin_default_applied = true\nupdate_check = false\nshow_visualizer = true\n' > $T/config/taskbeat/config.toml
unset WAYLAND_DISPLAY
PULSE_SERVER=unix:/nao/existe XDG_CONFIG_HOME=$T/config XDG_STATE_HOME=$T/state xvfb-run -a -s "-screen 0 1920x1080x24" dbus-run-session -- timeout 8 ~/m2c/soak-src-base/target/release/taskbeat > $T/out 2>&1
echo "codigo $? (124 = ficou no ar os 8 s)"; tail -3 $T/out; ls $T/state/taskbeat 2>/dev/null; rm -rf $T
pgrep -ax 'taskbeat|Xvfb|paplay' || echo 'nada sobrou'
