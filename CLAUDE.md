# Taskbeat: regras do projeto

Widget de música em Rust (edição 2024) para a barra de tarefas do Windows, o
notch do Mac e uma ilha no Linux. Os planos estão em `docs/` e o que já foi
feito, por área, em `docs/historico/`.

**Retomando o trabalho da 2.0:** ler `docs/CONTINUACAO.md` primeiro (estado, fluxo
combinado com o dono, o que espera decisão e o que não está no git).

## O que nunca muda

- **`panic = "abort"` na release.** Qualquer panic fecha o app, e o
  `catch_unwind` não pega nada. Um panic vindo de dado externo (tag de música,
  arquivo, rede, config) é bug de severidade alta. Nada de `unwrap`, `expect`
  ou índice sobre dados externos.
- **Os testes ignoram o `panic = "abort"`.** Um teste verde não prova que a
  release não aborta: os casos de panic têm testes unitários diretos, e o soak
  (`soak.yml`, `tools/soak-local.*`) roda o **binário de `cargo build
  --release`**, nunca `cargo test`.

## Config (`src/config.rs`)

- **Carga tolerante.** Um `config.toml` que não abre inteiro não vira os
  padrões calado: o arquivo lido vai para `config.toml.bad` (sem sobrescrever
  um que existe: `.bad.1` … `.bad.5`), e ficam as chaves que ainda servem, uma
  a uma. Depois de uma carga tolerante, **não gravar** de imediato.
- **Nunca rebaixar a `version`.** Um arquivo de uma versão mais nova continua
  com o número dela, na carga e na gravação. A migração só anda para a frente.
- `sanitize()` antes de qualquer gravação, e todo `f32`/`f64` passa por
  `is_finite()` (o `clamp` deixa o NaN passar).
- Gravação sempre por `crate::files::write_atomic` (`.tmp` com o PID e um contador na mesma
  pasta, depois `rename`). Vale para `update.toml` e o cache de letras.
- Campo novo: com default (`#[serde(default)]` no `Config`) e teste de
  migração. Se quem já tem config não pode ganhar o padrão novo, a migração é
  **pela ausência da chave** (`keep_choices`), nunca só pela `version`: a 1.4.x
  regrava a v6 sem as chaves que não conhece e mantém o número.
- **`always_show_widget` é espelho:** ler com `idle_visible()`, mudar com `set_idle`.
- **Só `NotFound` é "nada salvo".** Um arquivo que não deu para ler vira `unread`: os
  padrões na memória e nenhuma gravação. "Restaurar padrões" é `reset_keeping`, nunca
  `Config::default()` por cima.
- Nos testes, `Config::path()` nunca é a pasta da pessoa (`TEST_PATH`).

## Tempo

- **`Option<Instant>` para "nunca" ou "há muito tempo"**, e nada de subtrair
  `Duration` de `Instant` (`Instant::now() - d`). Use `crate::clock`:
  `elapsed_or_max`, `since`, `back`, `secs_f32` (o
  `clippy::unchecked_time_subtraction` cobra).
- `Duration::from_secs_f32` dá panic com NaN, negativo ou infinito: use
  `clock::secs_f32`.
- Relógio que só soma por horas (animação contínua): `f64`, e ângulos
  reduzidos a uma volta antes de virar `f32`.

## Texto

- **Nunca fatiar uma string pelo índice achado em `to_lowercase()`.** O
  `to_lowercase` muda o tamanho em bytes ('İ' 2→3, 'K' Kelvin 3→1, 'ẞ' 3→2).
  Para achar separadores ASCII e cortar, use `to_ascii_lowercase()`, que
  preserva os offsets. O `to_lowercase` só serve para comparar.
- Textos novos nas 4 línguas (PT é a chave da tabela em `i18n.rs`).

## `unsafe`

- Todo bloco `unsafe` e cada `unsafe impl` tem um `// SAFETY:` **logo acima** (ou
  como primeira coisa dentro do bloco), que diz **por que** é seguro: dono do
  handle, tempo de vida, thread, tamanho. Nunca o que a chamada faz, e nada de
  texto genérico. `unsafe fn` tem `/// # Safety`. O CI cobra.
- **Se a justificativa não se sustenta, é um bug:** corrigir em commit próprio,
  não escrever um `SAFETY` falso. Uma fn segura não pode depender de quem chama:
  conferir dentro dela, usar um tipo fechado (`Class`, `Msg`, `Plain`) ou virar
  `unsafe fn`.
- Bloco por justificativa, sem mudar a ordem de `Drop` das guardas.
- Número no lugar de ponteiro (`MAKEINTRESOURCE`): `ptr::without_provenance`
  (`win::resource_id`), nunca `ptr::dangling`, que devolve o alinhamento.
- Lints no `[lints]` do `Cargo.toml` (um atributo no código vence a seção). O CI
  roda o clippy com `CARGO_BUILD_WARNINGS=deny`: nenhum aviso passa. Nada de
  `cargo clippy --fix`, nem de `allow(dead_code)` do crate inteiro.

- **A privacidade que sustenta um `SAFETY` não abre.** Um tipo fechado (`Class`,
  `Surface`, `Msg`, `Plain`) fica inteiro num módulo só: tipo, campos e quem o
  constrói. Nada de `pub(super)` em campo dele, nem de `pub(crate)` novo para
  alcançá-lo de outro arquivo.

## Módulos divididos

- Em `ui`, `overlay`, `lyrics_overlay` e `settings`, os estados e os tipos comuns
  ficam no `mod.rs`, com os campos privados (um filho enxerga o que é privado no
  pai); entre irmãos, só `pub(super)`, e nunca no campo de um estado. O caminho de fora
  é o do módulo
  (`ui::text`, `overlay::spawn`), reexportado no `mod.rs`.

## Desenho

- `ui::DrawCtx { cv, tr, s }` vai por `&mut`; o texto e o ícone recebem um `Ink`
  (fonte, cor, opacidade). Dentro de `cached_layer` o canvas é outro: monte um
  `DrawCtx` com o `cv` da camada e o `tr` do de fora. O `s` costuma ser a escala do
  `tr`, mas não sempre: os ícones em vetor escalam só por ele (a tela cheia da letra
  passa `s * 1.6` e `s * 1.5`).
- **Muitos `f32` seguidos trocados compilam:** structs de parâmetros sempre com os
  campos nomeados, e nada de tupla ou `new` posicional com mais de três `f32`. O
  clippy cobra o `too_many_arguments` (só a assinatura COM do `mixer.rs` sai).
- `fill_rrect` recebe **bordas** (`Edges`), não o `RectF`: refazer `x + w` em
  ponto flutuante muda pixel.

- **Fundo animado** (`lyrics_bg`): cada janela tem o seu `BgCache` e o solta quando se
  esconde; nada de cache único por thread.
- **Animação:** `anim::Spring` integra pela forma fechada (qualquer `dt`); mudar o alvo
  mantém a velocidade. Nada de somar `dt` numa mola à mão.
- **Abrir e fechar dos cartões** só pelo `card_motion` (`CardMotion::at`/`step`,
  `timed_pose`): o card, o "A seguir", a prévia das configurações e o GIF usam a mesma
  pose. Os parâmetros de cada estilo foram aprovados pelo dono olhando GIFs: mudar
  curva ou tempo pede GIFs e aprovação de novo.

## Windows: recursos e COM

- **Guardas:** `windows::core::Owned<T>` para `HBITMAP`, `HGDIOBJ`, `HICON`,
  `HANDLE` e `HLOCAL`; o `src/win/guard.rs` só para o que ele não cobre (`Dc`,
  `WindowDc`, `Select`, `ComInit`, todas `!Send`). Ordem de declaração (o Rust
  solta na inversa): `WindowDc`, `Dc`, `Owned<HBITMAP>`, `Select`. O `Select`
  cai primeiro e devolve o objeto antigo: um bitmap ainda selecionado num DC
  faz o `DeleteObject` falhar e vazar calado.
- Ícone compartilhado (`LoadIcon`, `LR_SHARED`) nunca vai para `Owned<HICON>`
  nem recebe `DestroyIcon`.
- **`ComInit`** balanceia o `S_FALSE`; `RPC_E_CHANGED_MODE` não recebe
  `CoUninitialize`. `new` é `unsafe fn`: declare antes dos objetos COM da thread,
  para cair depois deles.
- **O shell nunca em MTA:** threads que o usam ficam em STA e esperam com
  `win::wait::co_wait` (`CoWaitForMultipleHandles`, que atende as mensagens;
  o `COWAIT_DISPATCH_WINDOW_MESSAGES` só vale junto com o `DISPATCH_CALLS`);
  com zero handles ele não serve, use um `wait::Event`.
- **Sessão do SMTC:** comparar com `same_session` (`cast().ok()`, nunca o
  `PartialEq` do windows-rs, que dá `unwrap`). Uma assinatura falhada remove
  as que deram certo.

- **Versão compartilhada:** `media_version` só sobe com mudança visível. Nada
  de pegar carona nele como relógio: o que tem prazo (play otimista, seek)
  precisa do próprio timer, e a posição usa o `position_version`.

## Mac

- `osascript`/`curl` sempre com `stdin` nulo e as saídas em pipe, prazo e
  `wait()` depois do `kill()` (sem `Stdio` explícito o `spawn` herda as três).
- Seletor do `Target` só pelo `Msg`. Uma janela ou controle nunca é solto de
  dentro da própria ação ou do próprio `close`: fica guardado até o próximo.
- Thread própria com objetos do Cocoa: `autoreleasepool` em volta do corpo do
  laço. Um `NSTimer` invalidado não volta: guardar `Option<Retained<NSTimer>>`
  e recriar.

## Plataformas

- **Mac:** nada de `runModal` dentro de um bloco da fila principal (congela a
  ilha). Timers por `compat::common_timer` (common modes); os `with` de cada
  janela usam `try_borrow_mut`, nunca `borrow_mut`, porque um tick pode
  chegar no meio de outro.
- **Linux/Wayland:** uma superfície fechada é recriada com um `wl_surface`
  novo; nada de anexar buffer antes do primeiro `configure`. Arquivos vindos
  do player (capa) abrem com `O_NONBLOCK`, `is_file()` no arquivo aberto e
  limite de bytes; imagens têm limite de área antes de decodificar.

- **Linux, ilha:** `retry` é "a janela estava ocupada" (tenta de novo, sem pular
  a comparação com o último quadro); `dirty` é "desenhe sem comparar". Marcar
  `dirty` com a janela ocupada vira um redesenho por vblank, para sempre. A
  região de um quadro inclui a forma que estava na tela (`carry`, `on_screen`).
- **Versão antes do conteúdo:** ler `media_version`/`config_version` **antes** de
  copiar o que elas contam; o contrário perde a mudança que chegar no meio.
- **Linux, PulseAudio:** o estado só por ponteiro cru, pela raiz do
  `Box::into_raw` (que é o `ud`), com o laço travado antes de olhar. Nenhum
  `&`/`&mut Pulse` vivo através de uma `pa_*` (o `connect` e o `connect_record`
  chamam callbacks antes de voltar).

## Falhas

- `crash.log` (`src/crash.rs`): instalado antes de qualquer thread, em todos os
  modos. Só falhas, nunca música, título ou caminho tocado (`redact`). O gancho
  não usa trava nossa, `unwrap`, processo nem a saída padrão (no host da
  extensão ela é o protocolo do navegador). Só cobre panic do Rust.
- Erro mostrado à pessoa: variante com tipo e texto nas 4 línguas
  (`UpdateError::message`); o detalhe técnico vai para o log.

## Trabalho

- Commits `tipo(área): descrição em português` (`fix(letras): …`,
  `ci(...)`, `docs(...)`), um por PR do plano, terminando com a linha
  `Co-Authored-By:` combinada. Commit só de docs leva `[skip ci]`.
- **Formatação:** `cargo fmt` antes de cada commit (`rustfmt.toml`: só opções
  estáveis); o CI do Linux roda `cargo fmt --all --check`. Nada de
  `rustfmt::skip` sem o motivo escrito ao lado.
- **A `release/2.0` chega à `main` por merge commit**, nunca por squash nem
  rebase: o `.git-blame-ignore-revs` guarda o hash do commit da formatação, que
  deixaria de existir.
- Suíte antes de entregar, uma por vez na máquina: `cargo fmt --all --check`,
  `cargo test --locked` e
  `--release` no Windows; `cargo clippy --all-targets --locked` no Windows e
  com `--target aarch64-apple-darwin` (nenhum aviso); `cargo test` e clippy no
  Linux pelo WSL (`CARGO_TARGET_DIR` no ext4); o CI do Mac no branch.
- `graphify-out/` é gerado e não vai para o git.
- Toolchain fixo em `rust-toolchain.toml` (a partir da `release/2.0`): trocar
  de versão é um PR próprio. Nada de `RUSTUP_TOOLCHAIN` nos workflows.

## Medição

- PR `perf`, ou mudança que roda por quadro: medir antes e depois com
  `tools/measure.ps1`/`tools/measure.sh` e `TASKBEAT_FRAMESTATS=1`, contra a
  base em `docs/medicoes/`.
- Ponto de medição novo: `crate::stats::frame`/`wake`, lendo o relógio só
  dentro de `stats::enabled()`, para desligado custar um `if`.
- **Alocação por quadro** (teste): `alloc_count::count`, um `GlobalAlloc`
  contador só em `cfg(test)`, por **thread** (`thread_local`, sem panic
  dentro do alocador). O widget e a ilha parados têm um teto em teste.
