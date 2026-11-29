# Histórico: Linux

## 1.4.3 (branch `hotfix/1.4.3`, etapa 1)

**PR-14 `fix(linux): capas enormes ou caminhos especiais`** (B8, B9)
- `src/linux/gfx.rs`, `read_capped`: comum a `file://` e a caminho puro. Abre
  com `O_NONBLOCK` (um FIFO não prende a thread no `open`), confere
  `is_file()` no arquivo já aberto (sem `metadata` antes, por causa do TOCTOU)
  e lê no máximo 16 MB. `artUrl=/dev/zero`, pastas e FIFOs são recusados.
- Limite de área `w·h ≤ 4096²` no cabeçalho, antes de decodificar, mantendo
  `MAX_SIDE = 8192` por lado: PNG depois do `decode_headers`; JPEG com o
  `dimensions()` movido para antes do `decode()`; WebP no lugar da checagem
  por lado (o `set_memory_limit` do image-webp não limita os pixels).
- `src/linux/media.rs`: uma thread só de capas (`Covers`), com fila de 1; a
  URL nova substitui a que esperava, e a que já carregava termina e vai para o
  cache. Antes era uma thread por URL, sem limite.

**PR-15 `fix(linux): ilha sobrevive a monitor removido e a compositores lentos`** (B10, B11)
- **B10:** o `closed` da layer-surface fechava o app. Agora `Wl::recreate`
  cria um `wl_surface` novo, com viewport e escala fracionada novos (a antiga
  agora é destruída). Ordem de destruição: layer, viewport, escala
  fracionada, superfície. Depois: os `set_*` iniciais, região de entrada
  vazia e commit sem buffer; o `configure` chega pelo laço normal (sem o
  `roundtrip` de 3 s do `open`). `frame_pending` zerado e pool novo.
  Só recria com alguma tela; sem nenhuma, espera o `global` de um
  `wl_output` novo. No máximo 5 recriações em 10 s, depois desiste (o app
  fecha como antes). Eventos de uma superfície destruída são ignorados pela
  geração no userdata.
- Telas: `global`/`global_remove` de `wl_output` no `Dispatch` do registro;
  na remoção, `release()` (versão ≥ 3), sai de `outputs` e de `entered`, e
  `rescale()`.
- **B11:** `configured` só zera quando o tamanho **lógico** muda, com espera
  máxima de 500 ms (o protocolo não promete `configure` a um `set_size`). O
  timeout não vale antes do primeiro `configure` de uma superfície nova.

**Correção da revisão:** sem nenhuma tela, a ilha esperava girando o laço a
100% de CPU (o `due` do quadro já tinha passado e o `poll` voltava na hora).
Agora o `Window::suspended()` faz o `timeout()` esperar só o descritor da
janela, que acorda com o `global` da tela nova ou com o `configure`.

**Testado num Sway headless (WSL, `WLR_BACKENDS=headless`):** com
`swaymsg create_output` e `swaymsg output HEADLESS-1 disable`, a ilha é
recriada na tela que sobrou; com todas desligadas por 10 s, o app fica vivo e
sem gastar CPU; com uma tela nova, é recriada de novo, recebe o `configure` e
aparece na captura (`grim`).

**Não verificado:** Wayland real com monitor físico. O KDE (desligar o monitor externo) e o Sway
com um monitor de verdade ficaram para uma máquina com compositor.

**Pendente (M2):** V10, V11 (o `curl` morto sem `wait()`), V12, D11 a D14, A9
e A10.

## 2.0 (branch `m2a`, etapa 2a, M2)

**PR-26 `perf(linux): X11 com SHM, menos commits e laços que não giram`**
(D11-D14, V10-V12, A9, A10)
- X11 com MIT-SHM: dois segmentos em rodízio, liberados pelo `ShmCompletion`;
  o attach é conferido, e **qualquer** erro (inclusive um assíncrono da
  extensão) volta ao `put_image`, com o buffer reaproveitado.
- Wayland: a área de clique vai no `commit` do quadro; sem quadro em 100 ms,
  vai sozinha.
- D-Bus: `Err` do `read_write`, `POLLHUP`, `POLLERR`, `POLLNVAL` ou descritor
  negativo contam como queda; conexão nova com backoff de 1 a 30 s, na mídia e
  na bandeja (que pede de novo o nome de instância única).
- PulseAudio: um evento de tempo só, 400 ms gravando e 2 s parado, adiantado
  por `audio::poke` (música, card, opções); cache pid→ancestral de 10 s;
  `pa_stream_unref` no `on_context_state`; `monitors` refeito a cada leitura.
- `wait()` depois de cada `kill`; o `xdg-open` esperado numa thread.
- Sinais: `sigaction`, e o tratador só escreve no pipe de acordar (criado
  antes). O portal fica numa thread de fundo, com `SettingChanged`; `ReadOne`,
  e `Read` com erro.

**Correções da revisão:** a lista de monitores troca só no fim; o SHM desligado
solta os segmentos no servidor; um `ShmCompletion` sozinho não roda o laço.

**Em execução (WSL):** o D-Bus morto (199% → 0,1% de CPU), o SHM no Xvfb e o
`SIGTERM` limpo. **Não verificado:** PipeWire, o portal e o XWayland do GNOME.

**Pendente:** a ilha parada redesenha a 62 quadros/s sem player (já era assim).

## 2.0 (branch `m2b`, etapa 2b, M2)

**`perf(linux): tira o MIT-SHM do X11`** (decisão do dono): o `ShmCompletion`
acordava o laço uma vez a mais por quadro e a CPU empatava na medição da 2a. Fica
o `put_image` em faixas com o buffer reaproveitado. Na medição da 2b, o X11
tocando gasta cerca de 0,5 ponto de CPU a mais que com o SHM (e menos que antes da
2a).

**`fix(linux): ilha parada não redesenha a cada vblank`**
- Causa medida (`WAYLAND_DEBUG=1` no Sway): depois do `commit`, o `release` do
  outro buffer acorda o laço 0,2 ms depois, com o quadro ainda pendente; o
  `render` com a janela ocupada marcava `dirty`, que pula a comparação com o
  último quadro, e o `done` desenhava outro igual. 124 despertares e 62 quadros
  por segundo parado; agora **0 e 0**.
- `retry` (só tenta de novo) separado do `dirty` (desenhar sem comparar).
- O redesenho a mais escondia outros defeitos, corrigidos juntos: o fim de uma
  animação com o card aberto (`carry`: a região do quadro seguinte inclui a
  dela); as barras congeladas ao pausar (`had_sound` mantém o ritmo até elas
  zerarem); restos da forma maior ao fechar, e da forma parada que some sem
  nenhum quadro no meio (`on_screen`).
- Com um quadro pendente e ritmo, o `timeout` espera a janela em vez de girar o
  laço até o `done`.
- Testes com uma janela de mentira (`Fake`), que falham no código antigo.

**`fix(linux): ilha que abria sem a música`**: a música era copiada antes de ler
a versão dela (3 de 100 aberturas no X11 com o player já tocando; 0 de 300
depois). As versões são lidas **antes** do que contam.

**`fix(linux): estado do PulseAudio só por ponteiro cru`**
- Nada de `&mut Pulse` longo: `(*p).campo` pela raiz do `Box::into_raw`, que é
  também o `ud`. `with_pulse` trava antes de olhar o estado (`Locked`, RAII).
- `f32` lido por bytes; `pa_context_connect` que falha sem FAILED tenta de novo.
- Testado com o PulseAudio 17 do WSLg atrás de um proxy derrubado 7 vezes:
  reconecta e grava em todas, com a memória estável. **Não verificado:**
  PipeWire.

**PR-33:** `SAFETY` em todos os blocos. Corrigido pelo que eles revelaram: o
retorno do `pipe2` (sem descritores, o pipe de acordar virava a entrada padrão);
o `pitch` do FreeType conferido antes da cópia; o tamanho do quadro conferido no
`present` do Wayland; o comentário do `Db` (o `FcCharSetCopy` soma referência).

**Da revisão:** eventos lidos no `before_poll` esperavam o próximo despertar
(`has_events`, no X11 e no Wayland); sem o `ShmCompletion` ele podia não vir.

**Pendente:** o `fd` do inotify não é fechado se a thread sair.

## 2.0 (branch `m2c`, etapa 2c, M2)

- A divisão do `ui` e o `DrawCtx` (ver `windows.md`): o Linux usa o `notch.rs` e
  partes do `ui`. O aviso de teclas (`ui/osd.rs`) não é usado aqui, e o reexporte
  dele leva `allow(unused_imports)` só no Linux.
