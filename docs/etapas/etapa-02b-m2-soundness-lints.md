# Etapa 2b: soundness, lints e SAFETY (M2, PR-29 a PR-33)

**Estado:** aceito pelo dono em 29/11/2026.

**Base:** `origin/release/2.0` = `e801524`. O trabalho vai para o branch novo
`m2b`. A `release/2.0` só avança (fast-forward) depois do aceite do resultado. A
correção do menu nasce na `hotfix/1.4.3` (`6a1274c`) e chega ao `m2b` por merge.

**Fontes:**
- `docs/plano-implementacao-2.0.md` (PR-29 a PR-33) e
  `docs/plano-proximas-versoes.md` (seção 1.5);
- o clippy rodado na `e801524` para Windows e `aarch64-apple-darwin`;
- a consulta à documentação de 28 e 29/11/2026 ("Doc consultada", no fim). O
  que ela mudou no plano está marcado com **[doc]**.

As linhas citadas são da `e801524`.

## Decisões desta etapa (rodada de perguntas)

| Pergunta | Resposta |
|---|---|
| SHM do X11 | **Tirar**, mantendo o buffer reaproveitado |
| Bug do menu da bandeja (fecha o app na 1.4.2) | Corrigir na **`hotfix/1.4.3` e na 2.0** |
| Escopo extra | Os quatro: ilha parada do Linux, `crash.log` no Windows e no Linux, configurações e navegador, soundness baixa |
| PulseAudio | **Ponteiro cru**, com empréstimos curtos |
| Blocos `unsafe` grandes | Quebrar **só onde a justificativa muda** |

Adotado sem pergunta, por recomendação da doc ou por já ter sido combinado:
- uma sessão de implementação, em sequência;
- `rust-version = "1.100"`, e não 1.88;
- `panic` do perfil de dev continua `unwind`;
- o Taskbeat do dono **não é fechado** nesta etapa: a única medição é no WSL.

## O tamanho, medido

`undocumented_unsafe_blocks` na `e801524`:

| Alvo | Pendentes | Mais concentrados |
|---|---|---|
| Windows (`--all-targets`) | 335 | `overlay` 38, `lyrics_overlay` 29, `mixer` 19, `taskbar` 19, `setup` 18 |
| Mac | 96 | `mac/text` 25, `mac/audio` 16, `mac/compat` 10 |
| Linux | não medido; 79 `unsafe {` por texto | `linux/audio` 38, `linux/text` 12 |

Os 4 de `alloc_count.rs` estão nas duas primeiras linhas. Outros avisos do
clippy hoje (sem os lints de `unsafe`): 59 no Windows e 41 no Mac. Desses, 23 e
22 são `too_many_arguments`, que o PR-39 (2c) resolve.

## Ordem

0. **Hotfix do menu**, na `hotfix/1.4.3`, e merge no `m2b`.
1. PR-29, em commits separados por item.
2. Linux: tirar o SHM, depois a ilha parada, depois o PulseAudio.
3. `crash.log`, configurações e navegador, soundness baixa.
4. PR-30, PR-31, PR-32 e PR-33.
5. Clippy do CI passando a falhar com aviso.
6. Suíte inteira, `graphify update .`, revisão por workflow, correções, suíte de
   novo.
7. Push só de `hotfix/1.4.3` e `m2b`. Disparo manual de `windows.yml`,
   `macos.yml` e `linux.yml` **nos dois**, conferindo antes que nenhum job
   publica a partir de um branch.
8. Relatório.

## O que cada item faz

### Hotfix `fix(windows): menu da bandeja refaz o layout quando os itens mudam`

`menu.rs:624-637`: depois do `on_keep`, `st.entries` troca e `st.l` fica o
antigo. `draw` e `hit` indexam `entries[row.entry]`.
- **Encolhe** (letra ligada → clicar em "Letra na tela" tira o item "Travar"; ou
  a música some com o menu aberto): índice fora, e com `panic=abort` o app fecha.
- **Cresce** (ligar a letra; a música aparece): as linhas apontam para o item
  errado, e o clique executa outra ação.

Correção: refazer `layout(...)`, a altura e a posição da janela (o menu da
bandeja fica preso embaixo), a superfície, e limpar `hot`/`pressed` se a linha
sumiu. As bolinhas (`knobs`) passam a ser casadas **por id**, não por posição.
- Teste unitário sem janela: encolher e crescer a lista e chamar `hit` e o
  desenho em todas as linhas.
- O teste tem de falhar no código antigo (conferir antes de corrigir).
- Nada de bump, notas ou tag.

### PR-29 `refactor: soundness, lints e estratégia de panic`

**`Cargo.toml`**
```toml
rust-version = "1.100"

[lints.rust]
unsafe_op_in_unsafe_fn = "deny"

[lints.clippy]
undocumented_unsafe_blocks = "warn"
unchecked_time_subtraction = "warn"   # sai do main.rs
collapsible_if = "allow"              # o estilo do projeto prefere ifs separados
too_many_arguments = "allow"          # temporário: o PR-39 (2c) remove
```
- **[doc]** Nada de grupo `restriction`, `static_mut_refs` (já é deny na edição
  2024), `allow_attributes` ou `multiple_unsafe_ops_per_block`.
- **[doc]** Atributos no código vencem a seção; por isso o `#![warn(...)]` sai.
- Tirar `objc2-core-video`, sem nenhum uso em `src`, e a feature `shm` do
  `x11rb`.

**Ícones da bandeja** (`tray.rs:26-27`)
- `static mut` vira `AtomicPtr<c_void>`, com `swap(null)` antes do
  `DestroyIcon`. É limpeza: só a thread principal os usa.
- **[doc] Não usar `ptr::dangling()` no `PCWSTR(1 as *const u16)`**, como o plano
  dizia: ali o 1 é `MAKEINTRESOURCE(1)`, e o `dangling::<u16>()` daria o recurso
  2. Usar `std::ptr::without_provenance(1)`, numa `const fn` só, também em
  `setup.rs` (`1 as _`).
- **Proibido `cargo clippy --fix`** nesta etapa.

**Panic (D-5)**
- Sair com o `catch_unwind`, `PANICS` e `MAX_PANICS` de `mac/notch.rs:149-190` e
  `mac/lyrics.rs:71-87`, com os comentários que prometem recuperação. Ficam o
  `try_borrow_mut` e o gancho de panic.

**Código morto** (`main.rs:15`)
- Sai o `allow(dead_code)` do crate inteiro. Os itens só do Windows ganham
  `#[cfg(windows)]`; o que é usado só em teste, `#[cfg(test)]`.
- O `allow` por módulo só fica onde o código é comum e o uso depende do sistema,
  com o motivo ao lado.

**Erros com tipo**
- `http.rs`: `enum HttpError`, com `Display`, no lugar do `String`.
  - Windows: `HRESULT_FROM_WIN32` → código WinHTTP.
  - **[doc]** curl: usar `exit.code()`, hoje ignorado. O corte por tamanho é
    nosso (`kill`), então vira `TooLarge`, e não o código de saída.
- `update/error.rs`: `enum UpdateError { Network(NetKind), Tls, Http(u16),
  TooLarge, Protocol, Signature, Version, Incomplete { got, want }, Io { op,
  kind, raw }, Internal(String) }`.
  - **[doc]** `StorageFull` **e** `QuotaExceeded` são disco cheio.
  - `sig::check` separa "a CNG falhou" de "assinatura inválida".
  - 403 e 429 são `Http(n)`, não rede.
  - A mensagem mostrada passa pelo i18n, **nas 4 línguas**. O `update.log`
    continua com o detalhe técnico.
- A segurança do atualizador não muda: sem assinatura válida, nada é gravado.
  Os testes de `sig` e do e2e continuam passando sem alteração de regra.
- `install.rs:128`: se `write_synced` falhar, apagar o `NEW` parcial.

**Lints pequenos**
- Os avisos que sobrarem nos três alvos: `manual_contains`, `unnecessary_unwrap`
  (`menu.rs`), `if_same_then_else` (`demo_gif.rs`), `manual_is_multiple_of`,
  `neg_multiply`, `chunks_exact_to_as_chunks`, `manual_checked_ops` etc.
- `Rc<Vec<u32>>` → `Rc<[u32]>` só onde não há cópia nova por quadro.
- `build.rs:15`: versões do SDK comparadas como números.

### Linux

**Tirar o SHM** (`linux/x11.rs`, reverte parte do `b0cb766`)
- Saem `Shm`, os segmentos, `present_shm`, `shm_done`, `disable_shm`, `only_shm`,
  o `quiet_wake` do trait `Window` e seu uso em `island.rs:869`.
- **Fica:** o `put_image` com `buf` reaproveitado, as faixas e a área de clique
  no mesmo commit (Wayland).

**Ilha parada** (`island.rs:500-505`)
- Causa provável: `render()` com a janela não pronta marca `dirty`; ao liberar o
  quadro, o `dirty` pula a comparação de assinatura e desenha, o que pede outro
  quadro.
- Correção: um `retry` separado, que só pede nova chamada em 100 ms e **não**
  pula a assinatura. O `dirty` continua quando `present` falha (o canvas já
  mudou e a região seguinte pode ser menor), quando a chamada é `force` e
  quando a aparência muda (`:310`).
- **Medir antes de corrigir**, para confirmar a causa; se não confirmar, parar e
  relatar em vez de empilhar hipóteses.
- Aceite no Wayland (Sway headless): parado, **0 redesenhos e no máximo 5
  despertares por segundo** da ilha; tocando e com o card, sem piora.
- No X11: tocando, perto dos 29 despertares por segundo da base.
- Conferir: monitor removido e recolocado, troca de tamanho, abrir e fechar o
  card, clique na área certa, troca de música.

**PulseAudio** (`linux/audio.rs`)
- `Handle { ml, p }`, com `p = Box::into_raw` e nunca mais um `&mut Pulse` longo.
- `with_pulse` trava **antes** de olhar o estado, com um guarda RAII que
  destrava.
- `connect`, `query_*`, `schedule_check` e `update` recebem `*mut Pulse`; todo
  `ud` é a raiz (`p.cast()`).
- **[doc] As duas trocas vão no mesmo commit.** Trocar só o `ud`, mantendo
  `&mut Pulse` nos parâmetros, cria uma violação real de `noalias`: o
  `pa_context_connect` chama o callback de estado de forma síncrona.
- Regra: nenhum `&`/`&mut Pulse` vivo através de uma `pa_*` que pode chamar
  callback, nem passado a outra função nossa.
- **[doc]** `from_raw_parts::<f32>` da leitura vira `chunks_exact(4)` com
  `from_le_bytes`.
- **[doc]** Se `pa_context_connect` devolver erro sem FAILED, ligar o
  `ctx_retry`; hoje nunca reconecta.

### `feat(diagnostico): crash.log no Windows e no Linux`

- O gancho de panic do Mac vira um módulo comum: mensagem, thread e pilha.
- Windows: `crash.log` na pasta da config. Linux: `$XDG_STATE_HOME/taskbeat`
  (senão `~/.local/state/taskbeat`).
- Instalado antes de qualquer thread, inclusive no modo só configurações e no
  instalador. O host da extensão também, **sem escrever na saída padrão**, que é
  o protocolo do navegador.
- Só falhas: nada de música, título ou caminho de arquivo tocado. Teto de
  tamanho, com uma cópia `.old`.
- O gancho não pode dar panic: nenhuma trava nossa, nenhum `unwrap`. O aviso do
  sistema (`WER`) continua.
- Teste: em processo filho, um panic provocado só em teste grava a linha.
- Só cobre panic do Rust; violação de acesso ou `abort` de outra biblioteca
  continua sem registro. Documentar isso.

### `fix(windows): abrir o navegador fora do empréstimo das configurações`

- `settings.rs:4188` e `:4193`: `licenses::open` e `open_install_page` rodam
  dentro do `with_ui`. Passar para uma `Action` executada fora, como o
  `setup.rs:1057` já faz.
- `settings.rs:1377`: `borrow_mut` vira `try_borrow_mut`, com recuo.
- Procurar no mesmo arquivo outra chamada que bombeie mensagens dentro do
  `with_ui`. O caso é plausível e não demonstrado.

### `fix: soundness de baixa gravidade`

| Onde | O quê |
|---|---|
| `webext.rs:472-475` | `TOKEN_USER` sobre `Vec<u8>` → buffer `Vec<u64>` |
| `mixer.rs:673-686` | `&[u16]` sobre `Vec<u8>` → leitura sem alinhamento e limite pelo buffer |
| `webplayer.rs:473`, `:547` | `GdiFlush` antes de ler os bits |
| `vsync.rs` | `win::wait::Event` nos dois campos; some o `unsafe impl` e o vazamento de `wake`/`tick` nos erros |
| `audio.rs:131-151` | no timeout da ativação, o blob sobrevive à função |
| `audio.rs:335` | o evento é fechado depois do cliente |
| `mac/audio.rs:187` | ponteiro dos buffers pela raiz (`&raw const`) |
| `mac/audio.rs:28`, `mac/compat.rs:23` | `get<T>` e `common_timer` viram `unsafe fn` ou tipos fechados |
| `linux/wayland.rs:469-471` | conferir o tamanho de `frame` antes da cópia, sem subtração que estoure |
| `linux/text.rs:150` | corrigir a justificativa do `Db`: é referência contada, não cópia |

Já feito na 2a e **fora** da lista: o tamanho conferido no `mac/gfx.rs`.

### PR-30 a PR-33 `docs(unsafe): comentários SAFETY e escopo mínimo`

| PR | Arquivos |
|---|---|
| PR-30 | `overlay`, `lyrics_overlay`, `taskbar`, `main` (o `unsafe {}` gigante quebrado por chamada) |
| PR-31 | `mixer`, `audio`, `volume`, `vsync`, `media`, `webext`, `webplayer` |
| PR-32 | `setup`, `launchers`, `settings`, `text`, `tray`, `menu`, `appicon`, `system`, `update/`, `win/`, `http`, `cover`, `i18n`, `licenses`, `shots`, `alloc_count`, `examples/` **[doc]** |
| PR-33 | Mac e Linux |

- O comentário diz **por que** é seguro (dono do handle, tempo de vida, thread,
  tamanho), nunca o que a chamada faz. Texto genérico copiado é rejeitado na
  revisão.
- **[doc]** Posição aceita pelo lint: linha logo acima do `unsafe` ou do
  statement, ou a primeira coisa dentro do bloco. Não vale no fim da linha.
- **[doc]** Um comentário **por** `unsafe impl` (`Send` e `Sync` separados).
  `unsafe fn` ganha `/// # Safety`.
- **[doc]** `define_class!` do objc2: revisar à mão o `#[unsafe(super(...))]` e
  os métodos, porque o lint não cobra.
- Padrão repetido 3 vezes ou mais vira função segura, quando ela pode mesmo
  garantir a pré-condição. **Uma fn segura não pode depender de quem chama.**
- Se, ao escrever, a justificativa não se sustentar, **é um bug**: corrigir em
  commit próprio e relatar, não escrever um SAFETY falso.
- Nenhuma mudança de comportamento nestes commits além da quebra de blocos.

### Clippy do CI

Depois do PR-33:
- `unnecessary_safety_comment = "warn"` no `[lints.clippy]`;
- nos três workflows, **só no passo do clippy**:
  `CARGO_BUILD_WARNINGS: deny` e
  `cargo clippy --all-targets --locked --keep-going`. **[doc]** Estável desde a
  1.97; `RUSTFLAGS` recompilaria tudo e não deve ser usado.
- Conferir que um aviso de propósito faz o passo falhar, sem levar isso ao
  commit final.

## Pronto (definição desta etapa)

- [ ] **Suíte inteira verde, uma por vez na máquina, nesta ordem:**
  1. `cargo test --locked` e `--release` no Windows;
  2. clippy **sem nenhum aviso** no Windows e no `aarch64-apple-darwin`;
  3. WSL: `cargo test --locked` em debug e release, e clippy sem aviso;
  4. CI dos três sistemas por dispatch no `m2b` e na `hotfix/1.4.3`.
- [ ] Na `hotfix/1.4.3`: `cargo test` em debug e release no Windows.
- [ ] **Medição no WSL** (`docs/medicoes/2.0-m2b.md`): ilha no Wayland e no X11,
      parada, tocando e com o card, antes e depois. O Taskbeat do dono não é
      fechado; se algum passo precisar disso, **parar e perguntar**.
- [ ] `graphify update .` no fim.
- [ ] **Docs:** `docs/historico/<área>.md`; regras novas no `CLAUDE.md` (SAFETY,
      PulseAudio, `retry` x `dirty`, `crash.log`, `without_provenance`, lints);
      este plano em `docs/etapas/`; linhas corrigidas nos dois planos gerais.
- [ ] **Commits:** um por item acima, `docs` com `[skip ci]`, todos com
      `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- [ ] **Revisão:** um `Workflow` com 4 revisores e até 3 verificadores por
      achado. Os revisores só leem e não rodam testes:
  1. unsafe/FFI e recursos por sistema, **lendo os SAFETY como afirmações a
     refutar**;
  2. panics de dados externos e compatibilidade da config;
  3. consumo parado e por quadro;
  4. regra de negócio (menu, atualizador, mensagens nas 4 línguas).

  Um commit feito **depois** dessa revisão com mudança de comportamento recebe
  um revisor próprio antes do relatório.
- [ ] **Relatório:** o que mudou por item; contagem de `unsafe` antes e depois;
      tabela de medição; bugs que os SAFETY revelaram; achados corrigidos e
      descartados; o que não foi verificado; branches e hashes; CI.

## Fora do escopo

- **A 2c:** rustfmt, divisão de arquivos e `DrawCtx`.
- **A 1.4.3:** bump, notas, tag e PR para a `main`.
- **Publicação:** merge na `main`, PR, tag, release e avanço da `release/2.0`.
- O card aberto que ignora mudança de cores, e o fechamento sem causa visto uma
  vez na 2a (o `crash.log` é a próxima chance de achar).

## Riscos

| Risco | Proteção |
|---|---|
| Centenas de comentários sem conteúdo | A lente 1 tenta refutar cada justificativa |
| Quebrar `unsafe` muda a ordem de `Drop` | Guardas na ordem da 2a; sem mudança de lógica nos PR-30 a 33 |
| PulseAudio sem servidor real no WSL | CI do Linux e teste com servidor nulo, se houver; senão, "não verificado" |
| `dead_code` só aparece num alvo | Clippy nos três antes do push |
| Conflito do merge da hotfix | O `menu.rs` é igual nos dois branches hoje |

## Doc consultada

Duas consultas (lints e panic; soundness por sistema), na doc oficial e no fonte
local das versões do `Cargo.lock`. O bug do menu, o gancho só no Mac, o `tray`,
o `dirty` e os trechos do PulseAudio foram conferidos no código pela sessão pai.
O resto vem das consultas e **a implementação pode refutá-lo**.

| Item | Fonte | Efeito |
|---|---|---|
| `undocumented_unsafe_blocks` | fonte e testes do clippy 1.100; CHANGELOG 1.95 | Posição do comentário e um por `unsafe impl` |
| `[lints]` | Cargo Reference, manifest e lints | Vale para o pacote todo; atributos vencem |
| `static_mut_refs`, `unsafe_op_in_unsafe_fn` | Edition Guide 2024; rustc lints | O primeiro já é deny; o segundo sobe a deny |
| `rust-version` | Cargo Reference, rust-version e resolver | 1.100, igual ao toolchain |
| `build.warnings` | Cargo Reference, config; releases 1.97 | `CARGO_BUILD_WARNINGS=deny` só no clippy |
| `catch_unwind`, `set_hook` | doc da std; Reference, Unwinding | Inócuo com abort; o gancho roda antes do abort |
| `ptr::dangling`, `without_provenance` | doc da std (1.84) | Corrige o PR-29 |
| Aliasing de `&mut` | Reference, behavior considered undefined | PulseAudio |
| `pa_context_connect` e `pa_stream_connect_record` síncronos | PulseAudio 17, `context.c` e `stream.c` | As duas trocas juntas |
| Threaded mainloop | doxygen do PulseAudio | Trava recursiva e obrigatória |
| `CreateEventW`, I/O sobreposto | Microsoft Learn | Os `Send`/`Sync` se sustentam |
| `CreateDIBSection` | Microsoft Learn | `GdiFlush` |
| `ShellExecuteW` | Microsoft Learn | Extensões COM em STA |
| `FcCharSetCopy` | fontconfig | Justificativa do `Db` |
| WinHTTP e curl | Microsoft Learn; everything.curl.dev | Classificação dos erros |
| `io::ErrorKind` | doc da std (1.83 e 1.85) | Disco cheio e cota |
