#!/bin/bash
# Soak da base no WSL. Espera o servidor de som, avisa (wsl-pronto.flag) e só começa
# com o vai.flag, para sair junto com o Windows. cancela.flag: sai sem rodar nada.
# uso: soak-wsl-base.sh <minutos> <pasta dos avisos> <valendo|ensaio> <sha do app> <sha do script>
MIN=$1; AV=$2; MODO=$3; SHA=$4; SHAS=$5
export TASKBEAT_SOAK_MARK=soak2c-base-$$
BIN=~/m2c/soak-src-base/target/release/taskbeat
OUT=~/m2c/soak-out-base
cd ~/m2c/soak-src || exit 1
unset WAYLAND_DISPLAY
[ "$(sha256sum "$BIN" | cut -d' ' -f1)" = "$SHA" ] || { echo "binário da base diferente do esperado"; exit 6; }
[ "$(sha256sum tools/soak-local.sh | cut -d' ' -f1)" = "$SHAS" ] || { echo "soak-local.sh diferente do esperado"; exit 6; }
[ -e "$OUT" ] && { echo "$OUT já existe: não sobrescrevo"; exit 5; }
pgrep -xi taskbeat >/dev/null && { echo "já há um taskbeat no WSL"; exit 7; }
echo "$(date -Is) esperando o servidor de som ($PULSE_SERVER), modo $MODO"
ok=0
for i in $(seq 1 60); do timeout 5 pactl info >/dev/null 2>&1 && { ok=1; break; }; sleep 3; done
[ $ok = 1 ] || { echo "$(date -Is) sem servidor de som depois de 60 tentativas"; exit 3; }
if [ "$MODO" = valendo ]; then
    ANTES=$(pactl get-default-sink)
    MOD=$(pactl load-module module-null-sink sink_name=taskbeat_soak) || exit 4
    limpa() {
        # Só processos desta execução (a marca no ambiente), fora este.
        for d in /proc/[0-9]*; do p=${d#/proc/}; [ "$p" = "$$" ] || [ "$p" = "$BASHPID" ] && continue
            tr '\0' '\n' 2>/dev/null <"$d/environ" | grep -qx "TASKBEAT_SOAK_MARK=$TASKBEAT_SOAK_MARK" && { echo "encerrando $p: $(tr '\0' ' ' <$d/cmdline 2>/dev/null | cut -c1-80)"; kill "$p" 2>/dev/null; }
        done
        pactl set-default-sink "$ANTES"; pactl unload-module "$MOD"
        echo "$(date -Is) fim; saída de som: $(pactl get-default-sink)"
    }
    trap limpa EXIT
    pactl set-default-sink taskbeat_soak
    export PULSE_SINK=taskbeat_soak
    echo "$(date -Is) saída nula: $(pactl get-default-sink) (antes $ANTES)"
fi
echo pronto >"$AV/wsl-pronto.flag"
echo "$(date -Is) pronto, esperando o vai.flag"
for i in $(seq 1 900); do
    [ -f "$AV/cancela.flag" ] && { echo "$(date -Is) cancelado antes de começar"; exit 0; }
    [ -f "$AV/vai.flag" ] && break
    sleep 1
done
[ -f "$AV/vai.flag" ] || { echo "$(date -Is) sem vai.flag: desisto"; exit 8; }
if [ "$MODO" != valendo ]; then echo "$(date -Is) ENSAIO: aqui começaria o soak de $MIN min com $BIN"; exit 0; fi
mkdir -p "$OUT"
echo "$(date -Is) início"
xvfb-run -a -s "-screen 0 1920x1080x24" dbus-run-session -- tools/soak-local.sh --bin "$BIN" --minutos "$MIN" --saida "$OUT"
R=$?
echo "$(date -Is) código $R"
exit $R
