#!/bin/bash
# Soak do WSL (tentativa única): Xvfb e D-Bus próprios, saída de som nula.
# Este processo mantém o Ubuntu no ar enquanto espera o servidor de som.
MIN=$1
export TASKBEAT_SOAK_MARK=soak2c-$$
OUT=~/m2c/soak-out; rm -rf "$OUT"; mkdir -p "$OUT"
cd ~/m2c/soak-src || exit 1
unset WAYLAND_DISPLAY
echo "$(date -Is) esperando o servidor de som ($PULSE_SERVER)"
ok=0
for i in $(seq 1 60); do timeout 5 pactl info >/dev/null 2>&1 && { ok=1; break; }; sleep 3; done
[ $ok = 1 ] || { echo "$(date -Is) sem servidor de som depois de 60 tentativas"; exit 3; }
ANTES=$(pactl get-default-sink)
MOD=$(pactl load-module module-null-sink sink_name=taskbeat_soak) || exit 4
limpa() {
    # Só processos desta execução (a marca no ambiente), fora este.
    for d in /proc/[0-9]*; do p=${d#/proc/}; [ "$p" = "$$" ] || [ "$p" = "$BASHPID" ] && continue
        tr '\0' '\n' <"$d/environ" 2>/dev/null | grep -qx "TASKBEAT_SOAK_MARK=$TASKBEAT_SOAK_MARK" && { echo "encerrando $p: $(tr '\0' ' ' <$d/cmdline 2>/dev/null | cut -c1-80)"; kill "$p" 2>/dev/null; }
    done
    pactl set-default-sink "$ANTES"; pactl unload-module "$MOD"
    echo "$(date -Is) fim; saída de som: $(pactl get-default-sink)"
}
trap limpa EXIT
pactl set-default-sink taskbeat_soak
export PULSE_SINK=taskbeat_soak
echo "$(date -Is) saída nula: $(pactl get-default-sink) (antes $ANTES); início"
xvfb-run -a -s "-screen 0 1920x1080x24" dbus-run-session -- tools/soak-local.sh --bin target/release/taskbeat --minutos "$MIN" --saida "$OUT"
R=$?
echo "$(date -Is) código $R"
exit $R
