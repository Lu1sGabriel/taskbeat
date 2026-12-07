# Histórico: Windows

## 1.4.3 (branch `hotfix/1.4.3`, etapa 1)

**PR-11 `fix: subtração de Instant sem risco de panic`** (B3, severidade baixa)
- `src/clock.rs`: `elapsed_or_max`/`since` (`checked_duration_since`), `back`
  (`checked_sub`) e `secs_f32` (`try_from_secs_f32`).
- `volume.rs` (`last_endpoint`, `last_read`) e `overlay.rs` (`last_input`,
  `last_sound`, `last_layout`) viram `Option<Instant>`. `last_layout = None`
  quer dizer "refazer o layout no próximo tick", o que antes era
  `now - 10 s`. O `osd_start` (`overlay.rs:1322`) e a prévia das
  configurações (`settings.rs:2366`) usam o `clock::back`.
- `#![warn(clippy::unchecked_time_subtraction)]` no crate (atributo; o
  `[lints]` fica para o PR-29).
- **Por que severidade baixa:** desde o rustc 1.97 o `Instant` do Windows
  começa em `u64::MAX/4` ns, então com o 1.100 não há panic logo depois do
  boot. Continua valendo porque não é garantia da API, o `rust-version =
  1.88` do PR-29 aceita compiladores em que o panic é real, e o
  `from_secs_f32(inf)` também dá panic.

**Não verificado:** se o binário publicado da 1.4.2 foi compilado com rustc
≥ 1.97 (o CI usava `rustup update stable`, sem registro da versão no
artefato).

## 2.0 (branch `m2a`, etapa 2a, M2)

**PR-20 `refactor(windows): guardas RAII para GDI, COM e LocalFree`** (V3, V4, V5)
- `src/win/guard.rs` só com o que o `windows::core::Owned<T>` não cobre: `Dc`,
  `WindowDc`, `Select` e `ComInit`, todas `!Send`, com teste de que o `Select`
  devolve o objeto antigo e de que o `RPC_E_CHANGED_MODE` não é balanceado.
- `ComInit` em todas as threads de produção, inclusive as que já soltavam à
  mão (`audio`, `launchers`). No atualizador ele fica na thread inteira
  (`update::run`): a guarda dentro do `after_start` soltaria o COM antes do
  `ShellExecute` do aviso.
- `webplayer.rs`: o `?` do `CreateDIBSection` não pula mais `DeleteDC` e
  `ReleaseDC`; uma janela sem área e um `bits` nulo saem antes.
- `webext.rs`: descritor de segurança em `Owned<HLOCAL>` vivo até o fim do
  `serve()`; `ready` e o evento do `accept` em `Owned<HANDLE>`; um evento por
  direção no `Pipe`, e o `Mutex` cobre também o `Write::write`.
- `tray.rs`: o `LoadIconW(IDI_APPLICATION)` de reserva é compartilhado e não
  recebe mais `DestroyIcon`.

**PR-22 `perf(windows): menos despertares parado`** (D5, D7, V6, V7, A3)
- Loopback do sistema por evento a partir da build 15063
  (`system::windows_build`, `RtlGetVersion`), com 200 ms de buffer e espera de
  500 ms; se o `Initialize` falhar, um `IAudioClient` novo e a
  leitura a cada 10 ms de antes. A captura por processo tenta o 0 e cai para
  os 100 ms.
- **O D5 não saía só com isso.** Medido na build 26300, o evento bate a cada
  10 ms também no silêncio, no loopback do sistema e na captura por processo
  (a padrão, que manda silêncio com o player pausado): 100 despertares/s
  contra 94 do `sleep`. Depois de 2 s só de pacotes em silêncio (`Quiet`) a
  leitura é a cada 100 ms: pausado, 105,5 → 15,4 despertares/s.
- **Correções da leitura lenta** (segunda rodada): no loopback do sistema o
  buffer é de 200 ms (aceito com o evento; com 0 vêm 22 ms, e lendo a cada 100
  ms saía 22% do áudio, o mais velho), e o intervalo é no máximo metade do
  `GetBufferSize`, que vai para o log. **Na captura por processo a duração
  pedida é ignorada** (sempre 10 ms), e o estouro guarda os ~30 ms mais novos:
  fica a cada 100 ms, e perde até ~70 ms do som que volta.
- `drain` separa nada, silêncio e som. Só pacotes em silêncio levam ao descanso;
  250 ms sem pacote o zeram (uma leitura vazia sozinha, não: acontece entre
  pacotes, em até 1 de 16 leituras).
- O limiar vem da `sensitivity_db` (`dsp::quiet_peak`: 8e-6 em 0 dB, 5e-7 em
  +24), e um teste o prende ao piso das barras de −24 a +24. Um limiar fixo
  pelo pior caso (4e-7) **nunca descansa aqui**: sem nada tocando, o dispositivo
  manda um resíduo de 0,7 a 1,3e-6. Por isso, com a sensibilidade em +24 a
  captura segue acordando 100 vezes por segundo.
- `last_sig` só fica depois de um `present` que deu certo (ele devolve `bool`):
  um quadro que o Windows recusa é tentado no próximo tique.
- `src/win/wait.rs`: `co_wait` (`CoWaitForMultipleHandles`) e `Event`. A
  `mixer-names` e o `Watch` dos apps seguem em STA e agora atendem as
  mensagens enquanto esperam. **Medido:** na build 26300 o
  `COWAIT_DISPATCH_WINDOW_MESSAGES` sozinho dá `CO_E_NOT_SUPPORTED` numa STA
  comum (a doc diz que vale); com `DISPATCH_CALLS` junto ele funciona, e um
  teste confere que a mensagem da janela é atendida.
- `keep_on_top` só com aviso (`WM_WINDOWPOSCHANGED` com mudança de ordem ou
  `EVENT_SYSTEM_FOREGROUND`) ou a cada 2 s; o hwnd da barra fica guardado por
  até 2 s (`IsWindow` e `TaskbarCreated` o descartam antes).
- `mixer.rs`: `Names::prune` a cada leitura (V6).
- `vsync.rs`: factory guardada; procura a saída de novo com `IsCurrent()`
  falso, 2 s depois de um erro e a cada 30 s sem saída (V7).

**PR-21 `fix(windows): assinaturas do SMTC e redesenho a cada 2 s`** (V1, V2, D6)
- Uma assinatura que falha remove as que deram certo; a sessão é comparada por
  `same_session` (QI de `IUnknown` com `.ok()`). **Medido** com o player de
  teste: `GetSessions` e `GetCurrentSession` devolvem a mesma instância entre
  leituras (5 de 5).
- `media_version` só sobe com mudança de verdade. A posição tem
  `position_version`, que sobe quando sai mais de 0,15 s do que os leitores
  somam. A comparação é com a **âncora** deles, não com a leitura anterior:
  com a velocidade em 1,1x cada leitura erra pouco e a soma passaria batida.
- **Coisas que pegavam carona no redesenho de 2 s** e ganharam um gatilho
  próprio: refazer a linha da letra no salto, soltar o play otimista e o seek
  da letra (timer `T_SETTLE`, 2,1 s) e conferir o aleatório/repetir da página
  quando os botões são ligados nas opções.

- As cores do sistema (a cada 30 s) só redesenham se mudaram: pausado ou parado
  são **0** redesenhos por minuto (eram 30 a 32).

**Correções da revisão:** a letra acompanha o volume e o mixer com a música
pausada; a capa grande da tela cheia é pedida quando a extensão conta a música;
aleatório e repetir na `WidgetSig`; posição na `HeroSig`.

**Descartado na revisão:** o laço dos apps girando com zero coisas para vigiar
e um `co_wait` com erro (exige duas falhas independentes e improváveis).

**Pendente:** o app fechou sozinho uma vez no cenário `card` da **base**
(`release/2.0`), sem crash registrado e sem repetir; causa não encontrada. Por
imagem, o widget na frente da barra com o menu Iniciar aberto não foi conferido
(a ordem Z lida pelo sistema é igual à da base).

**PR-23 (Windows):** o cache de máscaras de texto (`src/text_cache.rs`) não
aloca na consulta; teste de alocação por thread (`src/alloc_count.rs`).

**PR-28 (Windows):** `exe_icon` por `SHDefExtractIconW`; o locale do
`CreateTextFormat` é o do usuário (`GetUserDefaultLocaleName`).

## 1.4.3 (branch `hotfix/1.4.3`, etapa 2b)

**`fix(windows): menu da bandeja refaz o layout quando os itens mudam`**
- Um interruptor troca os itens com o menu aberto, e as linhas (`Layout::rows`)
  apontavam para os índices antigos. Encolher ("Letra na tela" tira "Travar"; a
  música some e leva o cabeçalho) dava índice fora, que com `panic = "abort"`
  fechava o app (a 1.4.2 tem o defeito); crescer fazia o clique executar o item
  vizinho.
- `State::replace_entries` refaz layout, altura e posição (`place`, com o pé do
  menu parado), segue `hot`/`pressed` e as bolinhas **pelo id** e recalcula o
  que está embaixo do ponteiro. Dois dos cinco testes falham no código antigo.

## 2.0 (branch `m2b`, etapa 2b, M2)

**PR-29 (Windows):** ícones da bandeja em `AtomicPtr`; o recurso 1 do
executável por `win::resource_id` (`without_provenance`: o `ptr::dangling` de
`u16` seria o recurso 2); `[lints]` no `Cargo.toml`.

**`fix(windows): abrir o navegador fora do empréstimo das configurações`**
- `licenses::open` e `open_install_page` rodam por uma `Action::Open`, fora do
  `with_ui`; `open` recua se a tela está na mão. Plausível, não demonstrado.

**Soundness de baixa gravidade:** `TOKEN_USER` em buffer alinhado; `wide_at` no
bloco de versão (sem alinhamento, com limite); `GdiFlush` no `webplayer`;
`wait::Event` no `vsync`; parâmetros da captura por processo no heap; evento da
captura fechado depois do cliente.

**PR-30 a PR-32:** `SAFETY` em todos os blocos. O que eles revelaram, corrigido
em commit próprio:
- ícone de app da Store: pacote que sai entre as duas chamadas dava um ponteiro
  nulo lido como texto (`appicon.rs`);
- o PROPVARIANT da captura por processo continuava na pilha;
- formato de mix com quadro menor que os canais: índice fora na leitura (panic);
- fns seguras que dependiam de quem chama: `reg_dword`, `set_default`,
  `take_str`, `Surface::new`, `with_dib`, `create_window`, `register_class`;
- a letra desligada logo depois de ligada deixava a thread viva sem janela.

**Da revisão:** `ComInit::new` é `unsafe fn` (o contrato é que os objetos do
apartamento caem antes da guarda; o Direct2D e o DirectWrite dos `thread_local`
ficam de fora).

**Pendente:** o shell ainda é usado em MTA em três lugares (`media` pelo
`appicon::from_apps_folder`; overlay e web-player pelo `window_aumid`); o `Drop`
do `TextRenderer` solta o DC antes do alvo do Direct2D (sem efeito documentado);
`update::install::restart` com `tray_hwnd` 0 não fecha o app.

## 2.0 (branch `m2c`, etapa 2c, M2)

Nenhum pixel, comportamento ou mensagem muda nesta etapa.

**PR-35 a PR-38: divisão de `ui`, `overlay`, `lyrics_overlay` e `settings`.** Só
código movido, por um script que separa os itens sem reescrever linha. A
comparação dos itens por tokens (sem espaços, vírgulas finais, `pub(super)`, `use`,
`mod` e o `//!` do topo) só acusa cabeçalhos repetidos (`impl X {`, `mod tests {`,
`use super::*`), um `use` repetido que saiu do teste do `ui` e um comentário do
`enum Key`, que citava um arquivo que saiu. Fora da conta: os `//!` e comentários de
outros arquivos que citavam os arquivos antigos, os dois `#[path]` do `settings`, que
saíram, e o `allow(unused_imports)` do Linux no reexporte do `ui/osd.rs`. Nenhum campo
foi aberto, e nenhum `pub(crate)` novo. Arquivos além dos do plano:
- `ui/theme.rs` e `ui/parts.rs`: cores e peças comuns;
- `overlay/flyout.rs`: o card; o `overlay/acrylic.rs` guarda o `Surface` inteiro e
  os cartões simples, porque o aviso de teclas lê os campos dele;
- `lyrics_overlay/input.rs`: o mouse;
- `settings/frames.rs`: o que anda a cada quadro.

**PR-39: `DrawCtx`.** 57 funções no Windows (35 no Mac, as mesmas) tinham mais de
7 argumentos. `DrawCtx` e `Ink`, e structs com sentido próprio: `Edges`, `Xform`,
`FadeClip` (`render`); `PlayBtn`, `ToggleState`, `SliderPos`, `Finish`,
`UpNextFrame`, `OsdFrame` e o `BgSpec`, que já existia (`ui`); `PreviewSpec` (ilha); `Paint`, `Scaled`,
`LyrStyle`, `AreaSpec`, `Dash`, `Spin` (letras); `NavItem`, `Segments`, `Wall`,
`CardSpot`, `LyricsPreview` (configurações); `Switch` (`look`). As chamadas foram
trocadas por script, argumento a argumento, e conferidas pelas capturas.

## 2.0 (branch `m3a`, etapa 3a, M3)

**PR-41a `feat(anim): mola com integração exata`.** `anim::Spring { x, v, target }`,
com ω e amortecimento: a forma fechada da mola crítica (e da subamortecida, só para
o "Estourar") dá a posição e a velocidade em qualquer `dt`, então um passo de 5 s
(o PC dormiu) é tão certo quanto 300 de 1/60 s, e 60, 120 e 144 Hz passam pela mesma
curva. `respond(s)` põe 95% do caminho em `s` segundos, saindo do repouso (ω =
4,744 / s). Mudar o alvo mantém a posição e a velocidade. Para quando a amplitude que
falta (distância e velocidade juntas) é menor que o ε do canal; `dt` não finito ou
≤ 0 não anda, e nada vira NaN. Depois da leitura da sessão pai (`d5e6179`,
`7e65421`): resposta não finita vale "na hora", a resposta vai até 10 s (ω mínimo),
`eps` tem mínimo de 1e-6, os campos são privados e nenhuma entrada deixa NaN, e o corte
do passo longo é em ζ·ω·dt; assim o repouso sempre chega. O movimento aprovado não
mudou (as poses deram iguais).

**PR-41b `feat(animacao): movimento por molas nos estilos do card`.** O `Toggle`
(tempo normalizado com uma curva por estilo por cima) saiu. No lugar, o
`card_motion::CardMotion`: uma mola por canal da pose (deslocamento, escala e
opacidade) e, no "Estourar", o brilho e o anel num relógio disparado ao abrir.
- **Uma fonte só.** `CardMotion::at(open, t, …)` é a pose `t` segundos depois de
  sair do repouso, num passo só (a mola é exata). O card (`step` a cada quadro), o
  "A seguir" (`timed_pose`), a miniatura das configurações (`demo_pose`) e o GIF
  (`demo_gif::anim_grid`) usam as mesmas funções. Um teste confere a miniatura
  contra um card que recebe os mesmos cliques, quadro a quadro, a 60 e a 144 Hz.
- **Parâmetros** aprovados pelo dono em 06/12/2026, olhando os GIFs do protótipo
  (8 estilos × 3 velocidades, gerados do `58f19c8`), sem ajuste. A resposta de cada
  canal é uma fração da duração de antes (`anim::duration`, que continua): 0,6 na
  maioria; "Deslizar" 0,58 ao abrir e 2,07 ao fechar, com o alvo além da borda para
  cruzá-la com velocidade; opacidade de "Subir"/"Descer" 0,45 e do "Estourar" 0,2.
  O "Estourar" abre com ω·duração = 11,82 e amortecimento 0,465, a frequência e o
  amortecimento da curva de antes: passa de 1 em cerca de 3,9% e volta.
- **Duração**, do clique até assentar (aberto) ou sumir (fechado), calculada pela
  mola, × a de antes: abrir 1,01 a 1,21 (o pior é o "Deslizar"); fechar 0,97 a 1,00.
  O limite do plano era 1,25 (`repouso_no_limite`).
- **Interromper** só muda o alvo: o cartão segue de onde está, com a velocidade que
  tem. "Subir" e "Descer" voltam para o lado de onde vieram enquanto não assentaram.
  Reabrir no meio leva mais que antes (a mola faz a resposta inteira; o `Toggle`
  refazia só o pedaço andado): aprovado assim.
- **Fechar** termina quando o cartão sumiu de verdade: opacidade ≤ 0,004 (1 de 255)
  ou, no "Deslizar", quando passou da borda da barra.
- **Assentar redesenha.** A mola para a até ε do alvo, e o último quadro em movimento
  pode estar ainda escalado (≈1,0003) ou quase opaco (253 de 255). O `FlyoutSig` tem o
  `anim` (abrindo ou fechando), que muda no quadro em que o card assenta, e a pose
  parada é desenhada (achado da revisão, `4ba5693`).
- Continua: "Nenhuma" é seca; o primeiro passo saindo do repouso vale no máximo
  1/60 s (parado, o app desenha a 4 fps); `draw_posed` e as camadas não mudam; sem
  transformação (escala 1, sem brilho) o card desenha direto, como antes.
- Fora: `mixer_anim`, hover, ilha e vsync de 120/144 Hz (PR-60).
- Saíram também o protótipo lado a lado (`proto_*` do `demo_gif`, só em teste) e o
  `cfg(test)` do módulo. Os GIFs de comparação saem do `58f19c8`
  (`docs/etapas/prototipo-movimento/`).
