# Etapa 2c: rustfmt, divisão dos arquivos e DrawCtx (M2, PR-34 a PR-39)

**Estado:** aceito pelo dono em 29/11/2026.

**Base:** `origin/release/2.0` = `1004ef8`. O trabalho vai para o branch novo
`m2c`. A `release/2.0` só avança (fast-forward) depois do aceite do resultado.

**Regra da etapa:** nenhum pixel, nenhum comportamento e nenhuma mensagem mudam.
Um bug achado no caminho é registrado em `docs/historico/` e **não** é corrigido
aqui (exceção: um que impeça a etapa; nesse caso, parar e perguntar).

**Fontes:** `docs/plano-implementacao-2.0.md` (PR-34 a 39),
`docs/plano-proximas-versoes.md` (seção 1.5) e as medições feitas pela sessão pai
numa cópia descartável da `1004ef8`, marcadas com **[medido]**. O que a
documentação mudou está marcado com **[doc]**. As linhas citadas são da
`1004ef8`, antes do rustfmt.

## Decisões desta etapa (rodada de perguntas)

| Pergunta | Resposta |
|---|---|
| Largura do rustfmt | **160 com `use_small_heuristics = "Max"`** |
| Alcance do `DrawCtx` | **Todas** as funções com argumentos demais, exceto a assinatura COM do `mixer` |
| Divisão | **Os quatro** arquivos |
| Fim do M2 | **Soak local de 8 h nesta etapa**, com o Taskbeat do dono fechado e reaberto sem `--after-update` |

Adotado sem pergunta: uma sessão de implementação, em sequência; um commit por
PR; nada de função gigante quebrada em várias (só mover, e depois as assinaturas).

## O tamanho, medido

**rustfmt [medido]**, com as opções escolhidas: 72 arquivos, +4.828/−993 linhas,
`src` de 55.338 para 59.180 linhas. É idempotente e alcança todos os `.rs` do
repositório (Windows, Mac, Linux, `examples`). Sobram 70 linhas acima de 160,
quase todas textos e JSON. O clippy do Windows e do Mac continua **sem nenhum
aviso além dos de argumentos**: os `SAFETY` continuam no lugar certo. O Linux não
foi medido.

**Argumentos demais [medido].** O plano geral diz 23. Esse número só conta o que
não tem `allow`. Sem os `allow` espalhados:

| Onde | Funções |
|---|---|
| `ui.rs` | 16 |
| `settings_mock.rs` (o `#![allow]` do arquivo escondia) | 10 |
| `lyrics_view.rs` | 9 |
| `notch.rs`, `settings_controls.rs` | 5 cada |
| `settings.rs` | 4 |
| `render.rs` | 3 |
| `settings_lyrics.rs` | 2 |
| `look.rs`, `lyrics_bg.rs`, `setup.rs` | 1 cada |
| **Total no Windows** | **57** |

Na rodada de perguntas a sessão pai disse 47: faltavam as 10 do
`settings_mock.rs`. Como a resposta foi "todas", elas entram. O `mixer.rs:214`
fica com o `allow` (a assinatura é do COM). No Mac são 34 das mesmas funções; no
Linux, não medido: a sessão conta antes de começar.

## Ordem

0. **Referência:** capturas, custo por quadro e alocações da `1004ef8`
   (ver "Como se prova").
1. PR-34, em dois commits.
2. PR-36 (`ui`), PR-37 (`overlay`), PR-38 (`lyrics_overlay`), PR-35 (`settings`),
   um commit cada.
3. PR-39, em commits pequenos (ver abaixo).
4. Suíte, prova, `graphify update .`, revisão por workflow, correções, suíte de
   novo.
5. Push só do `m2c`; `windows.yml`, `macos.yml` e `linux.yml` por dispatch.
6. Relatório parcial à sessão pai e, com o ok do dono para a hora, o **soak**.
7. Relatório final.

## O que cada item faz

### PR-34 `style: rustfmt em todo o projeto`

`rustfmt.toml`:
```toml
max_width = 160
use_small_heuristics = "Max"
```
- **[doc]** As duas opções são estáveis no rustfmt 1.11 (`rustfmt --help=config`,
  sem "(unstable)"). O `cargo fmt` pega a edição 2024 do `Cargo.toml`. O
  `newline_style = "Auto"` (padrão) respeita o CRLF de um checkout no Windows.
- Nada de opção instável, nem de `rustfmt::skip` sem motivo escrito.
- **Commit A**, `style: cargo fmt`: só o `rustfmt.toml` e a saída do `cargo fmt`,
  sem um caractere à mão. Qualquer um pode conferir: `cargo fmt` sobre o pai dele
  tem de dar a mesma árvore.
- **Commit B**, `ci: cargo fmt --check e blame sem a formatação`:
  - `.git-blame-ignore-revs` na raiz com o hash **completo** do commit A
    (**[doc]** o GitHub lê esse nome na raiz; localmente,
    `git config blame.ignoreRevsFile .git-blame-ignore-revs`). Não mexer na
    configuração do git do dono;
  - `cargo fmt --all --check` num passo só do `linux.yml` (o rustfmt alcança os
    arquivos dos três sistemas);
  - conferir que um arquivo desformatado de propósito derruba o passo, sem levar
    isso ao commit;
  - `CLAUDE.md`: a regra do `cargo fmt` e a da linha de baixo.
- **Consequência:** o hash só vale enquanto o histórico não for reescrito. A
  `release/2.0` tem de chegar à `main` por **merge commit**, nunca squash ou
  rebase (o repositório permite os três).

### PR-35 a PR-38 `refactor: dividir …`

Só mover código.

| PR | De (linhas depois do rustfmt) | Para |
|---|---|---|
| PR-36 | `ui.rs` (3.469) | `ui/{mod, layers, icons, widget, card, mixer, osd, hit}.rs` |
| PR-37 | `overlay.rs` (2.746) | `overlay/{mod, window, frame_loop, input, acrylic}.rs` |
| PR-38 | `lyrics_overlay.rs` (2.257) | `lyrics_overlay/{mod, window, draw}.rs` |
| PR-35 | `settings.rs` (6.082) | `settings/{mod, window, model, layout, pages, preview, input, search}.rs` |

Os nomes `icons`, `osd` e `model` não estão no plano geral: são os ícones em
vetor e o OSD, que não cabem nos outros arquivos do `ui`, e o `get`/`set`/tabelas
das opções. A sessão pode juntar ou separar um arquivo se o resultado ficar mais
claro, dizendo no relatório.

Regras:
- **Os structs de estado e os tipos comuns ficam no `mod.rs`, com os campos
  privados** (`Overlay`, `St`, `Ui`, `Hit`…). **[doc]** Um módulo filho enxerga
  o que é privado no pai, e irmãos não se enxergam. Assim os `impl` movem para os
  filhos sem abrir nenhum campo, e só funções chamadas entre irmãos viram
  `pub(super)`.
- **A privacidade que sustenta um `SAFETY` não abre.** O `Class`, o `Surface` e
  qualquer tipo fechado cujo campo é parte da justificativa de um `unsafe` move
  **inteiro** (tipo, campos e quem os constrói) para um módulo só, com os campos
  privados nele. Nenhum `pub(super)` em campo desses tipos, nem `pub(crate)`
  novo.
- O caminho de fora não muda: `ui::text`, `overlay::spawn`, `settings::open`
  continuam valendo, com `pub use`/`pub(crate) use` no `mod.rs`.
- `settings_lyrics.rs` e `settings_controls.rs` viram
  `settings/lyrics_page.rs` e `settings/controls.rs` (`git mv`) e perdem o
  `#[path]`. **[doc]** O `#[path]` é relativo à pasta do arquivo e quebraria ao
  virar `settings/mod.rs`. O `settings_mock.rs` fica onde está.
- Testes (`mod tests`, `present_cost`) vão com o que testam; os nomes usados no CI
  (`shots::shots`, `lyrics_view::tests::…`, `present_cost`) não podem mudar.
- Não mudar ordem de declaração dentro de uma função, de `Drop` nem de
  `thread_local!`. Comentários e `SAFETY` vão junto, sem reescrever.
- `cargo fmt` no fim de cada commit (uma visibilidade pode requebrar a linha).

### PR-39 `refactor(render): DrawCtx`

O `DrawCtx { cv, tr, s, look, cfg }` do plano geral **não serve**: nenhuma das
funções de desenho comuns usa `cfg`, `text` e `glyph` não usam tema, e o `Look` do
`settings_mock` é outro tipo. Além disso, o `Canvas<'a>` tem tempo de vida
próprio, e `&'a mut Canvas<'a>` prenderia o canvas até o fim. Desenho:

```rust
// src/ui/mod.rs
pub struct DrawCtx<'a, 'c> {
    pub cv: &'a mut Canvas<'c>,
    pub tr: &'a mut TextRenderer,
    pub s: f32,
}
/// Como o texto ou o ícone é pintado.
#[derive(Clone, Copy)]
pub struct Ink { pub font: Font, pub c: Rgb, pub a: f32 }
```

- **Por referência (`&mut DrawCtx`)**, sem `Clone` e sem alocação. Os fechamentos
  de camada (`cached_layer`) recebem outro canvas: montar um `DrawCtx` novo com o
  `cv` deles e `ctx.tr` (o empréstimo é por campo).
- **O resto vira struct com sentido próprio**, perto de quem usa:
  `CardFrame`/`WidgetFrame` já são o modelo. Exemplos: o estado de um controle
  (`hot`, `en`, `sel`), a posição de um `slider`, `PreviewSpec` no `notch`, a capa
  com selo no `draw_art`. Juntar só para baixar a conta, sem um nome que faça
  sentido, é achado de revisão.
- **`render.rs` e a matemática:** o `RectF` é x, y, largura e altura. Trocar
  `x0, y0, x1, y1` por `RectF` refaz `x + w` em ponto flutuante e **pode mudar
  pixel**. O `fill_rrect` (103 chamadas) recebe um tipo de **bordas**
  (`Edges { x0, y0, x1, y1 }`), com os mesmos números de hoje. O mesmo cuidado em
  `blit_mask_xform`, `blit_mask_faded`, `lyrics_bg::layer` e `dashed`.
- **Ordem dos argumentos:** muitos são `f32` seguidos, e uma troca compila. Todo
  struct novo é montado com os campos **nomeados**; nada de tupla ou `new`
  posicional com mais de três `f32`.
- `settings_mock.rs` perde o `too_many_arguments` do `#![allow]`.
- Cada função com mudança de assinatura mantém o corpo. Nada de aproveitar para
  juntar `draw_art` com `draw_art_a` ou parecidos.
- Um commit por grupo: `DrawCtx` e textos; `ui`; `render`; `notch`; letras;
  configurações e controles; `settings_mock`; `setup`, `look` e o resto.
- **No fim:** `too_many_arguments` sai do `[lints.clippy]` (volta a valer o
  padrão), nenhum `allow`/`expect` dele fora do `mixer.rs`, e o CI passa a cobrar.

## Como se prova que nada mudou

1. **Formatação:** `cargo fmt` sobre o pai do commit A dá a árvore do commit A.
   A sessão pai refaz essa conta.
2. **Mover:** um script no scratchpad (fora do git) compara o arquivo antigo com
   os novos, por *tokens*: sem espaços, vírgulas finais e visibilidade, e fora
   `use`, `mod` e os cabeçalhos `impl X {`/`}`. A diferença que sobrar vai inteira
   no relatório, com a explicação de cada linha. Revisão com
   `git diff --color-moved=dimmed-zebra --color-moved-ws=allow-indentation-change`
   **[doc]**.
3. **Pixels:** todas as capturas dos três sistemas, antes e depois, comparadas por
   hash dos pixels:
   - Windows: `shots::shots`, `readme_mixer`, `widget_tints`, `demo_gif` e
     `lyrics_view_shots`, com `TASKBEAT_SHOTS_DIR` fora do repositório;
   - Linux: `notch_shots` no WSL; Mac: `notch_shots`, `mac_gifs` e `cover_shots`
     do CI (os artefatos da `1004ef8`, run 46280332612, contra os do `m2c`).
   - Antes, gerar a referência **duas vezes** e ver o que não é determinístico:
     essas ficam de fora do hash e vão para comparação visual, com a lista no
     relatório. Uma diferença em captura determinística é bug da etapa.
   - Configurações, OSD, instalador e pop-up só entram se uma captura os desenha.
     O que nenhuma captura cobrir vai listado como **não verificado**.
4. **Custo:** `card_frame_cost`, `card_bars_cost` e `present_cost`, cinco rodadas
   alternadas de antes e depois, com um A/A antes para saber o ruído. Aceite:
   diferença da mediana dentro do ruído. As alocações por quadro (testes com
   `alloc_count`) não sobem.
5. **Binário:** tamanho do `.exe` de release antes e depois (só informativo: as
   linhas dos panics mudam).

## Soak do fim do M2

- **Binário:** `cargo build --release` do hash final do `m2c`, com o CI verde.
- **Windows:** `tools/soak-local.ps1 -Minutes 480`. **Linux (WSL):**
  `tools/soak-local.sh` por 8 h, ao mesmo tempo. **Mac:** não dá (sem máquina);
  espera o `soak.yml`, depois que a 1.4.3 estiver na `main`.
- **Antes de rodar, duas correções no script**, em commit próprio:
  - o `LOCALAPPDATA` também vai para a pasta temporária (hoje só o `APPDATA`; o
    cache de letras do dono seria usado);
  - o `crash.log` (novo na 2b) fica no `APPDATA` temporário, que o `finally`
    **apaga**: copiar antes para a pasta de saída.

  Ler o que o app em `target\release` escreve fora dessas pastas (registro da
  extensão, `Run`, pipe), **no código e não no cabeçalho do script**. Se algo
  tocar o que é do dono, parar e perguntar. Um ponto já conhecido: com o Taskbeat
  fechado, o host da extensão do navegador do dono pode se ligar ao app do soak,
  pelo pipe de mesmo nome. Se isso atrapalhar a medição, dizer no relatório.
- **Hora:** a sessão avisa que está pronta e **espera**. A sessão pai pergunta a
  hora ao dono. Só então o Taskbeat é fechado, pelo "Sair" (nunca `Stop-Process`).
- **Durante:** o computador não pode suspender (o app tem um pedido para isso, com
  o ok do dono) e nada pesado roda junto.
- **Depois, com sucesso ou falha:** reabrir o Taskbeat instalado **sem nenhum
  argumento** e conferir versão, `config.toml`, as três chaves da extensão, o
  `Run` e o `update.log` iguais, fora a abertura nova.
- **Aceite:** os limites do script (1 MB/h, 10 handles/h, 1 thread/h), nenhum
  fechamento e nenhum `crash.log`. Se falhar, guardar tudo e parar.
- **Limite honesto:** música do dono tocando, ou a máquina em uso, entram na
  medição. O relatório diz o que houve.

## Pronto (definição desta etapa)

- [ ] **Suíte inteira verde, uma por vez, nesta ordem:** `cargo fmt --check`;
      `cargo test --locked` e `--release` no Windows; clippy sem nenhum aviso no
      Windows (também com `--features e2e`) e no `aarch64-apple-darwin`; WSL:
      testes em debug e release, e clippy; CI dos três por dispatch no `m2c`.
- [ ] O mesmo número de testes de antes (176 no Windows, 121 no WSL), ou a
      diferença explicada.
- [ ] As provas 1 a 5, com os números.
- [ ] `docs/medicoes/2.0-m2.md`: o fechamento do M2 (custo por quadro, soak e o
      que já foi medido na 2a e na 2b).
- [ ] **Docs:** `docs/historico/`, regras novas no `CLAUDE.md` (fmt, merge commit,
      privacidade dos tipos fechados, `DrawCtx`, campos nomeados), este plano, e as
      linhas corrigidas nos dois planos gerais (23 → 57, o desenho do `DrawCtx`).
- [ ] `graphify update .` no fim.
- [ ] **Commits** `tipo(área): …` com o `Co-Authored-By`; `docs` com `[skip ci]`.
- [ ] **Revisão:** um `Workflow` com 4 revisores e até 3 verificadores por achado,
      que só leem e não rodam testes:
  1. `unsafe`/FFI: privacidade dos tipos fechados, ordem de `Drop`, `SAFETY` que
     ficou longe do bloco ou deixou de valer;
  2. argumentos trocados no PR-39, função por função, contra a chamada antiga;
  3. consumo por quadro: cópias, alocações e empréstimos novos, camadas em cache;
  4. "só moveu?": comportamento, caminhos públicos, `cfg`, testes perdidos, textos
     nas 4 línguas.

  Um commit feito depois da revisão com mudança de código recebe um revisor
  próprio. Os revisores não revisam o commit A linha a linha (a prova 1 cobre).
- [ ] **Relatório:** o que mudou por item; as provas; achados corrigidos e
      descartados; bugs encontrados e deixados; o que não foi verificado; branch,
      hashes e CI.

## Fora do escopo

- Quebrar funções gigantes (`search_char`, `frame`, `build_layout`, `draw_card`).
- Os bugs e pendências conhecidos: shell em MTA em três lugares, barras da ilha do
  Mac ao pausar, `Drop` do `TextRenderer`, `restart` com `tray_hwnd` 0, `fd` do
  inotify, card aberto que ignora mudança de cores, instalador sem instância de
  teste.
- Outros arquivos grandes (`render.rs`, `config.rs`, `lyrics_view.rs`,
  `settings_mock.rs`).
- A 1.4.3: bump, notas, tag e PR para a `main`. Nada na `hotfix/1.4.3`, e a
  formatação **não** vai para ela.
- Merge na `main`, PR, tag, release e avanço da `release/2.0`.

## Riscos

| Risco | Proteção |
|---|---|
| Argumentos `f32` trocados compilam | Campos nomeados, capturas por hash, revisor 2 |
| `RectF` no lugar de bordas muda pixel | Tipo `Edges`; capturas |
| `pub(super)` abre um tipo que sustenta `SAFETY` | Regra própria; revisor 1 |
| Código que só compila num sistema | Clippy nos três antes do push |
| Uma tela sem captura muda sem ninguém ver | Lista explícita do "não verificado" |
| Uma correção 1.4.x depois da formatação conflita | Não há outra correção pendente; a hotfix já está contida na base |
| Hash do blame perdido num squash | Regra do merge commit no `CLAUDE.md` |
| Soak atrapalhado pelo uso da máquina | Hora combinada; relatório diz o que houve |

## Doc consultada

A doc online do rustfmt carrega as opções por JavaScript e não pôde ser lida; as
opções vêm da própria ferramenta instalada.

| Item | Fonte | Efeito |
|---|---|---|
| Opções do rustfmt, estabilidade e valores do `Max` | `rustfmt 1.11.0` (1.100.1): `--help=config` e `--print-config` | `rustfmt.toml` só com opções estáveis |
| `.git-blame-ignore-revs` | GitHub Docs, "Viewing and understanding files"; `git-blame` (local) | Nome na raiz, hash completo, commit B separado |
| Privado visível a descendentes, não a irmãos; `pub(super)` | Rust Reference, *Visibility and privacy* | Structs de estado no `mod.rs` |
| `#[path]` relativo à pasta do arquivo | Rust Reference, *Modules* | Tirar o `#[path]` do `settings` |
| `--color-moved`, `--color-moved-ws` | `git-diff` (local, git 2.56) | Revisão da divisão |
| `too_many_arguments` (limite 7) | clippy 1.100.1 rodado na cópia | 57 funções, e não 23 |
