# Etapa 2a (M2, PR-20 a PR-28): relatório da sessão de implementação

- Branch `m2a` = `2f7cdaa` (a partir de `release/2.0` = 441769f). Só push desse branch; sem PR, merge, tag.
- CI por dispatch no 2f7cdaa: Windows 46208101302, macOS 46208103818 (release pulado), Linux 46208106384: verdes.
- Suíte local: Windows 153/153 debug e release; WSL 106/106; clippy 59 (Windows) e 41 (Mac), iguais à base.
- Medição: `docs/medicoes/2.0-m2a.md`. Histórico por área em `docs/historico/`.
- Taskbeat do dono reaberto às 20:39:58 (pid 25924, 1.4.1, mesmo caminho e `--after-update=1.4.0`). Às 21:51:50 ele se atualizou sozinho para a 1.4.2 publicada (update.log) e segue aberto como pid 41388.
- Revisão: 15 achados confirmados (13 únicos), todos corrigidos; 1 descartado.

## Segunda rodada (4 itens do 8b04144)
- `m2a` = `e801524` (fix `2a95c7c` + docs). CI no e801524: Windows 46214805849, macOS 46214808684 (release pulado), Linux 46214811396: verdes.
- Suite local: Windows 156/156 debug e release; WSL 107/107; clippy 59/41 (iguais a base).
- Despertares/s: pausado 15,4; som do sistema em silencio 14,6; tocando 370,3. Redesenhos 0 nos dois primeiros.
- Item 1 nao se aplica a captura por processo (buffer sempre 10 ms). Item 2: zera apos 250 ms sem pacote, nao numa leitura vazia isolada.
- Taskbeat do dono (1.4.2) reaberto as 23:13:18, pid 2056.
