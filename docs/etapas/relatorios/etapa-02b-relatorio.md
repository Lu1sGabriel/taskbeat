# Etapa 2b (M2, PR-29 a PR-33): relatório da sessão de implementação

- `hotfix/1.4.3` = `4621d3b` (menu da bandeja). `m2b` = `e6898fe` (a partir de `release/2.0` = e801524, com merge da hotfix). Só push desses dois; sem PR, merge, tag, bump.
- CI por dispatch, verde nos três: m2b Windows 46236770389, macOS 46236772953 (release pulado), Linux 46236775268. Hotfix Windows 46233955831, macOS 46233958733 (release pulado), Linux 46233961950.
- Suíte local no código final: Windows 174/174 debug e release; WSL 121/121 debug e release; clippy 0 avisos nos três alvos (deny). Hotfix: 135/135 debug e release no Windows.
- `unsafe` sem SAFETY: Windows 336, Mac 96, Linux 82 -> 0 nos três. Blocos no código: 517 -> 668 (quebra onde a justificativa muda).
- Medição: docs/medicoes/2.0-m2b.md. Wayland parado 124 -> 0 despertares/s da ilha e 62 -> 0 redesenhos/s.

## Para o dono decidir / saber
1. SHM do X11: nesta medição o X11 tocando com put_image gasta ~0,5 ponto de CPU a mais que com SHM (1,15-1,48 contra 0,78), com metade dos despertares. A 2a tinha dado empate. A decisão de tirar foi cumprida.
2. Novo, fora do plano: `fix(linux): ilha que abria sem a música` (3 de 100 aberturas na base e no m2b; 0 de 300 depois).

## Bugs que os SAFETY revelaram (corrigidos, commits 696cdc3, b369682, 3331fe4)
appicon (PWSTR nulo), PROPVARIANT na pilha, quadro de mix menor que os canais (panic), fns seguras que dependiam de quem chama (reg_dword, set_default, take_str, Surface::new, with_dib, create_window, register_class, ComInit::new), letra desligada logo depois de ligada, janela das configurações do Mac solta na própria ação, pipe2 ignorado no Linux, pitch do FreeType, autoreleasepool do tap.

## Revisão
Principal: 4 lentes, 11 achados, 9 confirmados (8 únicos), todos corrigidos; 2 descartados (Plain com ponteiro cru no `set` do volume do Mac; `Pipe::new` segura no webext). Depois: revisor próprio dos commits novos 3 vezes (3 + 1 + 2 achados, todos corrigidos; a última rodada veio sem achados).

## Desvios do plano
UpdateError com detalhe dentro, sem `Version`/`raw`, com `Unsigned` e `Launch`; `put_image` e SHM como decidido; PR-30 a 33 escritos por 5 agentes desta sessão em arquivos disjuntos, conferidos por diff; os quatro extras feitos.

## Não verificado
Mac em execução (só CI); Windows em execução além do modo só configurações e dos testes (Taskbeat do dono não foi fechado); update-e2e.ps1 não foi rodado; PipeWire, portal, XWayland do GNOME, monitor físico, X de verdade; captura por processo ao vivo.

## Pendências achadas
Shell em MTA (media, overlay, web-player); barras da ilha do Mac devem congelar ao pausar; media::shutdown do Mac com PID reciclado; restart com tray_hwnd 0; fd do inotify; Drop do TextRenderer (DC antes do alvo D2D); `licenses:` morto no Target do Mac.

Taskbeat do dono: aberto o tempo todo (pid 2056 e o host 24536).
