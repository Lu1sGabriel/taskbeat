# PR-43/44: páginas no card e na ilha

Caminhos relativos a `src/` do `m2c` quando não digo outro. **[L]** lido, **[D]** deduzido. Nada foi compilado nem executado.

## Veredito
Os dois se sustentam, com quatro correções ao plano:
1. **[L] O card do Windows NÃO é `WS_EX_NOACTIVATE`.** `Class::Flyout` usa `WINDOW_EX_STYLE(0)` (overlay/window.rs:142). Abre com `SetForegroundWindow` (acrylic.rs:316, flyout.rs:380) e já trata `WM_KEYDOWN`/Esc (window.rs:97). O risco de `docs/plano-proximas-versoes.md:293` e o "Windows: ao focar…" do PR-45 (`plano-implementacao-2.0.md:562`) estão errados para o card. NOACTIVATE são o widget, o "A seguir", o aviso de teclas (window.rs:139-141) e a letra.
2. **[L] "O mesmo" na ilha não inclui o Esc.** Wayland usa `KeyboardInteractivity::None` (linux/wayland.rs:161). No X11, `override_redirect` sem `KEY_PRESS` (x11.rs:70-76). `WinEv` não tem tecla (linux/window.rs:18-36). No Mac, painel borderless não ativador (mac/notch.rs:205), sem `keyDown`, e o monitor global é só de mouse (:244). **O "monitor global que já existe" do PR-70 não serve para `⌥⌘F`.**
3. **[L] A capa está assada na camada `Card`** (card.rs:391-409). Não dá para deslizar a Player sobre um fundo comum sem separá-la.
4. **[D] Página mais baixa que a Player quebra o cache**: `grown` só estica (card.rs:379-383).

## Windows hoje [L]
- **Layout:** `build` → `with_launchers` → `with_mixer` (flyout.rs:20-28). O mixer fica embaixo de tudo. `grown` é a altura extra e `max_rows` limita à tela (:25-26).
- **Desenho:** `Card` (fundo e capa, altura fechada), depois `CardFinal` (faixa esticada e granulado), depois o conteúdo por quadro (card.rs:411-425). Refazer o fundo custa "~20 ms" (comentário, card.rs:376).
- **Camadas:** 1 por tag, exceto `Widget` (layers.rs:79). `forget_layers(Card)` só inclui `CardFinal` (layers.rs:114).
- **Altura:** `mixer_anim` linear, 0,24 s (flyout.rs:197), sem limite no 1º passo (o `Toggle` limita). Cada altura nova recria a DIB (acrylic.rs:69-72) e refaz `CardFinal`. Medido a 1x: 0,82 ms parado, 3,14 ms com altura mudando, `present` 0,374 ms (docs/medicoes/2.0-m2.md:16-22).
- **Acrílico:** com a janela à vista, `may_hide=false` devolve a captura antiga (acrylic.rs:290-294, flyout.rs:317). Mudar a altura não recaptura.
- **Hit:** layout feito uma vez por lote de eventos (input.rs:110). `hover_f` só muda em `Move`. Clique exige `pressed == up` (:218).
- **Roda:** sobre `MixVol` muda o app, sobre a lista do mixer rola, **no resto muda o volume** (:227-237).
- **Esc:** fecha, junto com `Deactivate`, se não há arrasto (:242-246). Não há `RegisterHotKey` no card (só na letra, lyrics_overlay/window.rs:348). O hook LL só lê Caps/Num (input.rs:15-19) e não deve ser estendido.
- **Fechar:** todo caminho cai no bloco flyout.rs:172-193, onde o mixer reseta.
- **Movimento reduzido:** não há leitura do sistema. Só `CardAnim::None`.

## PR-43: como fazer
**Estado:** `Overlay { page, page_from, page_anim: Spring }`, e `CardPage` em `ui/mod.rs` (a ilha usa). Ponha a página no **`CLayout` (`Default`)**, não no `CardFrame`: há 24 literais de `CardFrame` (13 em shots.rs) e o `CLayout` também serve ao player da letra (lyrics_view.rs:374, 455-470), que fica em `Player` sozinho. Botões entram por `with_pages()`, nunca no `build`, senão mudam letra, capturas e GIFs.

**Geometria:** mesma largura e mesma base da Player (mixer recolhido), com altura extra pelo `grown`. Uma só mola de altura: sair da Player chama `set_mixer(false)` e parte da altura atual. Duas animações juntas (mixer e página) dariam solavanco.

**Desenho na transição:**
- Parada em Player: o caminho atual **intacto**, sem camada nova (compor a capa por transparência daria ±1 de arredondamento [D]).
- Transição: um fundo sem capa esticado e duas camadas transparentes de conteúdo (`LayerTag::CardPage(p)`), compostas com recorte no corpo. A que sai fica **congelada**. A que entra só é refeita se a assinatura mudar (música, segundo, config).
- Custo [D]: um pico ao montar o fundo (~20 ms) mais uma rasterização; depois é só composição, mais barata que um quadro normal. Limite o 1º passo a 1/60 s para o pico não comer os 220 ms.
- Com altura variável some ~2,3 ms por quadro a 1x. **Altura igual sai bem mais barata.**
- `forget_layers(Card)` precisa soltar também `CardPage`.

**Armadilhas concretas [D]:**
1. `CARD_BARS` só é limpo dentro de `draw_card` (card.rs:417). Sem limpar, `redraw_card_bars` pinta **barras sobre a Library** a 30 fps. E `card_bars` (frame_loop.rs:445) deve exigir `Player`, ou a captura de áudio roda à toa.
2. `FlyoutSig` (mod.rs:366) sem página e progresso: o quadro é pulado.
3. Trocar no clique: limpar `hover_f`, `pressed`, `launch_press` e `tip`, refazer o hit em `mouse_f`, e **recalcular `cl` no mesmo lote**.
4. Arrasto ativo: recusar a troca (atalho global), como o Esc já faz.
5. **Autorrepetição do Esc:** o proc não olha o bit 30. Esc segurado voltaria e fecharia. Filtrar.
6. Separar `Escape` de `Deactivate`: perder o foco sempre fecha.
7. Abrir direto numa página (`Win+Alt+F`): progresso = 1, sem deslizar dentro da animação de abrir (`posed`).
8. Fechar reseta em :172-193, não no `flyout_open=false` (senão pisca Player durante o fechamento).
9. Autofechamento (frame_loop.rs:505) isenta só o mixer. Search com foco precisa de isenção (PR-71).
10. Sem música e sem "sempre visível", `want=false` fecha o card (frame_loop.rs:505-506): **a busca não abriria sem nada tocando**, que é o caso de uso principal. Resolver no M4/M6.
11. Opções que encolhem o card (sem progresso nem volume) podem zerar a faixa esticável. Aí o fundo é refeito a cada quadro (já ocorre com o mixer).

**Regra de input:** na transição vale só a página de destino, e só `Info` (inerte) e "voltar" até ~85% (precedente: ilha, `> 0.85`, mac/notch.rs:845). A dica só aparece parada. O "A seguir" fixa a posição pelo `flyout_box` (acrylic.rs:433), então uma página que cresce depois o cobre, como o mixer hoje.

**Movimento:** `CardAnim::None` ou `Motion::Off` = troca seca. `Reduced` = só esmaecer. Depende de PR-40 e PR-41. O teto de ~75 fps (vsync.rs:24) só sai no PR-60.

## PR-44: ilha
**[L]**
- Superfície fixa = card aberto mais sombra (notch.rs:108-110). `shape()` interpola fechada → aberta ou peek (:248). Forma, hit e região de entrada saem dela (mac:709,818; linux:512,592). **Não há cache de camadas**: fundo, sombra e texto são redesenhados na região.
- A capa é desenhada fora de `draw_open` (notch.rs:370-388).
- Mac e Linux compartilham só o desenho. `Anim`, `step`, hit, arrasto e `set_open` são **cópias** (mac:52-89 = linux:41-77).
- O Linux não tem atalhos, botão da letra nem mixer. Peek e aberta se excluem (`set_open` zera).

**Proposta [D]:**
- `notch::Pages` puro e compartilhado, testado nos três sistemas. `shape` recebe a altura interpolada e os quatro chamadores a passam.
- Transição: fundo uma vez e `draw_open` duas vezes com deslocamento e recorte. Sem camadas, o custo extra é o do texto (máscaras em cache). A capa já sabe interpolar: 72 → 32 do mini player sai de graça.
- Superfície: reservar a altura máxima **só com páginas ligadas**. Redimensionar no meio não serve: `relayout` zera o buffer, e no Wayland `set_size` espera o `configure` (wayland.rs:467-470), travando quadros. Custo de uma página de 420 pt a 2x: ~3,6 MB por buffer, contra ~1,9 MB (o Linux tem o `buf` e dois do pool).
- Não há limite pela altura da tela. Precisa de um teto.

**Linux, pontos frágeis:** `on_screen` e `carry` (linux:639) devem incluir a página, ou ficam restos. Idem `still`/`sig`. **`quiet_open` (:607) só vale em Player**, pois redesenha `l.viz`. `continuous()` manteria 30 fps numa lista parada; o Mac tem o mesmo.

**Fechar ao sair:** 320 ms (`LEAVE_DELAY`). Ao voltar para uma página menor o ponteiro cai fora e a ilha fecha: usar a união das formas até a animação acabar e até o próximo movimento. Roda sempre muda o volume (mac:988, linux:863). Voltar só por botão até o PR-45.

## Flag de debug
**[L]** Já existem variáveis lidas em runtime, também na release (`TV_DEMO_FLYOUT`, frame_loop.rs:104-106; `TASKBEAT_TEST_BARS`, :17). `cfg(debug_assertions)`/`e2e` só cobrem o atualizador, o log e a instância.

**Recomendo `TV_DEMO_PAGE=library|search`:** o parse constrói todas as variantes, então não há dead_code em nenhum perfil. `cfg(debug_assertions)` deixaria código morto na release, e **o CI não veria**: o clippy com `deny` roda só em debug (windows.yml:43-46, linux:51-52, macos:45-46), e os testes `--release` não negam avisos. Evite `allow(dead_code)` novo. Atenção: `notch.rs:14` silencia fora do Mac, `ui` fora do Windows (main.rs). Só o clippy do Mac cobra o `notch.rs`.

## Vale no M3?
**Não muito.** A beta.1 é "sem recurso novo visível", só o M6 consome as páginas, e o M5 só precisa de um ponto para o `burst`. Página vazia não decide o que é difícil: altura, rolagem, foco, mini player, autofechamento. O PR-61 (janela DWM) e o PR-63 (fundo animado) mexem justamente no fundo e na apresentação sobre os quais o cache de transição se apoia. E código sem consumidor exige a flag só para não ser morto.

**Recomendo mover 43 e 44 para a abertura do M6**, antes do 70, com a primeira Library real (fixadas, sem teclado). No M3 ficaria só a separação Escape/Deactivate, se couber no PR-45.

Se o dono quiser no M3: o 43 com altura igual à da Player e a variável de ambiente, e o 44 depois. A favor: tira o risco mecânico cedo.

## Decisões do dono
1. **Quando?** → M6 (reserva: só o 43 no M3).
2. **Esc:** 1º volta, 2º fecha no Windows; na ilha, botão voltar sempre visível e Esc só com o campo focado. → Sim.
3. **Roda fora da Player nunca muda o volume**, rola ou nada. → Sim.
4. **Altura:** nunca menor que a Player, com teto pela tela; sair com o mouse fecha como hoje, salvo campo focado. → Sim.

## Riscos
Pico do fundo no 1º quadro; restos na ilha do Linux; barras sobre outra página; retrabalho com 61/63; foco recusado pelo Windows no `SetForegroundWindow` (aí o Esc não chega).

## Testes
- **Hit por página:** varrer a grade. Library e Search nunca devolvem Seek, Vol, Mix* nem Launch; fora de ~85%, só Info ou voltar; apertar numa página e soltar na outra não clica.
- **Player igual:** capturas antes/depois por hash dos pixels, método da 2c (docs/etapas/etapa-02c…:195-203), com acrílico, mixer, atalhos, vertical, letra e `notch_shots`. Em suíte: quadro após Player → Library → Player byte a byte igual ao direto.
- `card_bars_update` devolve `None` fora da Player.
- Transição: retarget no meio, `dt` grande, `Off`, Esc repetido, troca com arrasto, música nova no meio.
- Linux com a janela `Fake` existente (island.rs:988): cobertura da região ao encolher e "parada não redesenha" na Library.
- Região de entrada contém a forma. Alocações: tetos atuais (0 e 7).
- `card_frame_cost` com cenário de transição. Alvo: p95 ≤ o de "altura mudando".

## Tamanho (estimativa minha)
- PR-43: 600-900 linhas com testes (G; M se altura fixa).
- PR-44: 450-650 (M-G, pelo Linux).
- Extrair o fundo e o conteúdo do `draw_card`: commit próprio, ~150 linhas, provado por hash.
