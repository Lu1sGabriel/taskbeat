# Etapa 3a (PR-40, 42, 41a, 41b): relatório

- Branch `m3a`: o último código é o `b87cc1f`. Depois do PR-41b vieram três rodadas de
  correções pedidas pela sessão pai: a leitura do diff, aprovada pelo dono, e as duas
  rodadas dos 3 revisores dela, que aprovaram a 3a na segunda. Mais os commits de docs. Tudo enviado por
  fast-forward de `c463fc7`, sem forçar. Nada de PR, merge, tag ou release.
- **CI verde nos três sistemas no `97235d9`** (o código é o do `b87cc1f`), disparada à mão
  pela sessão pai depois do `gh auth login` do dono. O `deny (advisories)` do Linux, que
  não bloqueia, falhou por dois avisos do `serde_json` que não atingem o Taskbeat (ver
  "CI no `m3a`"). A suíte local está verde nos dois lados.
- **A 3a está feita e espera o aceite do dono.** A sessão 2 (06 e 07/12/2026) fez o
  PR-41b; a sessão 1 (30/11/2026) está mais abaixo, como foi escrita.
- Marcas: [medido] saiu de execução nesta máquina; [conta] foi calculado; [dedução] não
  foi conferido.

## Sessão 2: PR-41b, movimento por molas (06 e 07/12/2026)

O dono aprovou em 06/12/2026 os 8 estilos como no protótipo, inclusive a interrupção no
meio mais longa que a de antes. Os parâmetros são os do protótipo, sem ajuste.

### Commits (sobre o `58f19c8`)

| Commit | O quê |
|---|---|
| `121de0f` | feat(animacao): movimento por molas nos estilos do card |
| `d0d824a` | fix(animacao): prévia começa com o card fechado do estilo |
| `4ba5693` | fix(animacao): card desenha a pose parada ao assentar (achado da revisão) |
| `de604d7` | docs: histórico, `CLAUDE.md`, planos, medições, `CONTINUACAO.md` e este relatório `[skip ci]` |
| `17da099` | fix(config): botões de restaurar padrões passam por uma função testada |
| `d5e6179` | fix(animacao): a mola sempre chega ao repouso |
| `7e65421` | fix(animacao): nenhuma entrada deixa NaN na mola |
| `c43dbbe` | docs: graphify, as três correções e o relatório `[skip ci]` |
| `1848671` | fix(animacao): dt inválido não tira o card do repouso |
| `2948757` | test(animacao): folga da velocidade do dy pelo deslocamento do estilo |
| `07359e1` | test(config): restaurar padrões testa com CONFIG_VERSION + 1 |
| `37d55a9` | docs: medições e relatório depois dos revisores da sessão pai `[skip ci]` |
| `015e1e3` | fix(animacao): pedido de abrir ou fechar conta com dt inválido |
| `b87cc1f` | test(config): versão mais nova como CONFIG_VERSION + 1 nos testes de carga |
| (este) | docs: rodada 2 dos revisores no relatório `[skip ci]` |

### O que mudou, por item

1. **`Toggle` → `CardMotion`, uma fonte só.** O card (`overlay`, `step` por quadro), o
   "A seguir" (`card_motion::timed_pose`), a miniatura das configurações
   (`settings::model::demo_pose`/`demo_len`) e o GIF (`demo_gif::anim_grid`) usam o
   `card_motion`. "Nenhuma" continua seca; o primeiro passo saindo do repouso vale no
   máximo 1/60 s; sem transformação o card desenha direto. Fora, como pedido:
   `mixer_anim`, hover, ilha e vsync de 120/144 Hz.
   - `CardMotion::closed(estilo)` (commit `d0d824a`): o cartão fechado do estilo (no
     "Deslizar", atrás da barra). A prévia começa nele antes do clique, como a base, e
     o "A seguir" termina nele.
   - Na prévia, o instante exato do clique (`t <= DEMO_GAP`, `t <= fechar`) ainda é o
     card parado, como no card de verdade, em que a pose do clique só anda no quadro
     seguinte.
2. **Limpeza:** saíram os dois `allow(dead_code)` de `card_motion.rs`, os dois do
   `Spring`, o `cfg(test)` do módulo (agora `cfg(any(windows, test))`: a ilha e o notch
   têm os seus), o `type ProtoStep` e todo o protótipo lado a lado do `demo_gif`
   (`proto_*`, `SPEED_NAMES`). Do `anim` saíram `Toggle`, `pose`, `spring`, `smooth`,
   `accelerate` e o `timed_pose` antigo. O `indice.py` diz que os GIFs de comparação só
   saem do `58f19c8`.
3. **Testes:** 199 no Windows (base `58f19c8`: 198), 139 no WSL.
   - `card_motion`: começa e termina no lugar, curvas contínuas (sem salto entre
     quadros), sentidos ("Subir"/"Descer" voltam pelo lado de onde vieram), "Estourar"
     passa de 1 e volta, repouso dentro de 1,25 × a duração de antes, a mesma pose a
     60/120/144 Hz, inverter em 20 pontos sem salto de posição nem de velocidade,
     "Nenhuma" e primeiro passo, desenho direto parado, "A seguir" no tempo, **zero
     alocação** (`nao_aloca`).
   - `settings::model::previa_igual_ao_card`: a miniatura contra um card que recebe os
     mesmos cliques, quadro a quadro, a 60 e a 144 Hz, com quadros extras em cada
     clique; o começo igual ao fim do laço.
   - `anim`: os 5 `mola_*` e `velocidades`.
   - **Saiu `padrao_igual_ao_de_antes`** (dito no commit `121de0f`): ele prendia o
     "Suave" às curvas de antes (24 px com "decelerate" ao abrir, 12 px com
     "accelerate" ao fechar), e o movimento aprovado é outro de propósito. As durações
     de antes continuam como base da resposta, conferidas em `repouso_no_limite`.
4. **Provas** (abaixo).
5. **Docs:** `docs/historico/windows.md` (PR-41a e 41b), regra nova no `CLAUDE.md`
   (abrir e fechar dos cartões só pelo `card_motion`; mudar curva ou tempo pede GIFs e
   aprovação), plano da 3a marcado, os dois planos gerais (PR-41 e F5 feitos),
   `docs/medicoes/2.0-m3a.md` e o `CONTINUACAO.md` (6.1 resolvido, branches e etapas).
6. **Suíte**, uma etapa por vez [medido]:
   - no `4ba5693`: Windows 199/199 e WSL 139/139, em debug e release;
   - no `7e65421` (o código final): Windows `cargo fmt --all --check`, `cargo test
     --locked` **203/203** em debug e em `--release`, `cargo clippy --all-targets
     --locked` com `CARGO_BUILD_WARNINGS=deny` sem aviso, também com `--features e2e` e
     com `--target aarch64-apple-darwin`; WSL (Ubuntu, `CARGO_TARGET_DIR` no ext4)
     `cargo test --locked` **143/143** em debug e release, clippy sem aviso, fmt.
7. **Revisão** (abaixo).
8. **`graphify update .`: rodou** no `7e65421`, depois das medições: o `graphify` foi
   instalado pela sessão pai (pacote `graphifyy` 0.9.105, por pipx). 5.941 nós,
   13.515 arestas, 277 comunidades; a saída fica em `graphify-out/`, fora do git.

### Correções pedidas depois da leitura do diff (aprovadas pelo dono)

A sessão pai leu o diff `origin/m2c..origin/m3a` e mandou três correções, cada uma num
commit com teste que falha antes. Todas falharam com o código antigo [medido]:

1. **`17da099`, restaurar padrões.** O teste do `6b566aa` só exercitava o
   `reset_keeping`; os botões do Windows (`settings/input.rs`) e do Mac
   (`mac/settings.rs`) montavam a config cada um no seu lugar. Os dois chamam agora
   `Config::restore_defaults` (o Mac guarda a língua, como antes; o Windows volta ao
   automático, como antes), e o `reset_keeping` ficou privado.
   `botao_restaurar_mantem_a_version` falhou com o corpo antigo do botão (`Config {
   login_default_applied: true, ..Config::default() }`) posto na função.
2. **`d5e6179`, a mola sempre para.** Resposta não finita vale "na hora", como zero,
   negativa ou NaN (ω infinito, que para no primeiro passo nos dois ramos); resposta de
   no máximo 10 s e ω do `tune` de no mínimo 0,4744 rad/s; `eps` zero, negativo ou não
   finito vira 1e-6. `mola_sempre_para` falhou com o código antigo em "respond(inf),
   ζ 1: não parou".
3. **`7e65421`, nada de NaN por fora.** Campos `x`, `v`, `target` privados (o
   `card_motion` lê por `x()`); `new` com `x` não finito começa em 0; `snap` não finito
   para no alvo; ζ NaN vira 1 (crítico). O corte do `U_END` passou de ω·dt para ζ·ω·dt,
   o envelope dos dois ramos: com ζ = 0,05, o corte antigo em ω·dt = 40 ainda deixava
   e^(−2) ≈ 14% do caminho. `mola_recusa_nan_por_fora` e `mola_passo_longo_sem_salto`
   falharam com o código antigo.

**O movimento aprovado não mudou** [medido]: um despejo das poses (fora do git) no
`17da099` e no `7e65421` deu igual, texto por texto. São 1.382.400 poses dos 8 estilos ×
3 velocidades × card e "A seguir" × barra embaixo e em cima, a 60 e a 144 Hz, com
fechar e reabrir em 8 pontos, mais a grade de 1 ms do `CardMotion::at`, os tempos do
`CardMotion::time`, o `timed_pose` e passos longos (0,3 a 60 s). Os limites novos ficam
longe dos valores do app (resposta abaixo de 2 s, `eps` de 5e-4 para cima) [conta].

### Provas

Detalhes e tabelas: `docs/medicoes/2.0-m3a.md`. Base = `58f19c8`, compilada numa pasta de
`target` separada, a partir de um `git archive`. As capturas e as medições rodaram no
`d0d824a`; o `4ba5693` veio depois (ver "Não verificado").

**Capturas determinísticas (método da 2c)** [medido]. Os 25 testes de captura
(`--ignored`), base duas vezes e novo duas vezes, 149 arquivos por rodada:
- iguais byte a byte em tudo, menos nos GIFs e quadros do `card_anims` e nas saídas do
  arnês de quadros (esperado);
- o `card_launchers` lê os apps da máquina: a 1ª rodada da base deu diferente, e base 2 =
  novo 1 = novo 2. Não é determinístico, fica fora.
- Arnês do card (60 Hz, 8 estilos × 3 velocidades): 1.424 quadros abertos e 1.494
  fechados nos dois lados, **todos iguais**; 0 diferenças entre quadros parados. Diferem
  os 636 quadros do meio. 36 quadros estão abertos na base e ainda andando no novo, e 10
  estão no meio na base e fechados no novo (5 iguais, 5 diferentes): é a duração nova.
- "A seguir": 7.151 poses abertas nos dois lados, 0 diferenças; 765 fechadas. As únicas
  trocas de classe são no começo e no fim do abrir (37 base aberta/novo andando, 8 o
  contrário).
- Prévia: 0 diferenças nos quadros parados; 6 trocas no instante exato do clique, em
  "Nenhuma" (quadros 15 e 57).
- Laço da prévia, "Normal" [conta]: "Deslizar" 1,760 → 1,831 s; "Estourar" 1,840 →
  1,878 s; "Suave" 1,640 → 1,639 s.

**Durações** (`repouso_no_limite`, "Normal", × a de antes) [conta]: abrir "Suave" 284 ms
(1,01; no "A seguir" 1,02), "Deslizar" 411 ms (1,21), "Subir"/"Descer" 346 ms (1,08),
"Estourar" 503 ms (1,09), "Zoom" 263 ms (1,01), "Esmaecer" 223 ms (1,01). Fechar: 0,97 em
todos, "Deslizar" 1,00. Limite 1,25.

**Custo ao abrir e fechar** (app de verdade, gancho que abre e fecha o card a cada 1,5 s,
`TASKBEAT_FRAMESTATS=1`, player de teste no mudo, 200 s por execução, ordem base, novo,
base, novo) [medido]:

| Estilo | desenho p50 base | p50 novo | p95 base | p95 novo | A/A p50 / p95 |
|---|---|---|---|---|---|
| Suave | 318 e 358 µs | 353 e 322 µs | 574 e 716 µs | 696 e 554 µs | +12,6% / +24,7% |
| Estourar | 3.578 e 3.352 µs | 3.136 e 3.134 µs | 5.350 e 4.272 µs | 4.276 e 4.205 µs | −6,3% / −20,1% |

- "Suave": o novo fica dentro da faixa da base.
- "Estourar": p50 6,5% abaixo da menor base; p95 dentro da faixa. São 6,8% mais quadros
  por minuto (1.080/1.090 → 1.155/1.162), o que bate com a abertura 1,09 × mais longa
  [conta]. Desenho por minuto [conta]: base ≈ 3,76 s, novo ≈ 3,63 s.

**Parado** (`tools/measure.ps1 parado`, 3 min cada) [medido]: CPU base 0,05 e 0,06%, novo
0,04 e 0,05%; 4,0 despertares/s nos quatro; nenhum quadro desenhado; working set
9,5 a 9,8 MB. **Não sobe.**

**Alocações:** `nao_aloca` = 0 (o `Toggle` também não alocava: 0 → 0); os tetos do
widget e da ilha parados continuam passando [medido].

**Binário** (informativo, com o gancho): 3.897.344 → 3.899.392 bytes.

### Correções dos 3 revisores da sessão pai

Os revisores leram `58f19c8..7e65421` e aprovaram nas três lentes: movimento e regras;
segurança, compatibilidade e testes; consumo e desenho. Os achados eram todos de
severidade baixa. Cada correção foi num commit próprio:

1. **`1848671`, `dt` inválido com o card parado.**
   - Antes, `dt.min(1.0 / 60.0)` com NaN andava 1/60 s, porque o `f32::min` devolve o
     outro argumento.
   - Com `dt` zero, negativo ou infinito o card não andava, mas o `run` já o passava para
     `Moving`.
   - Agora, parado (fechado ou aberto), `dt` não finito ou ≤ 0 não muda nada. O
     `frame_loop` manda 0,001 a 0,1 s, então isso não acontecia no app.
   - O `parado_desenha_direto` passou a conferir os dois repousos e falhou com o código
     antigo ("Smooth saiu do repouso com 0") [medido].
2. **`2948757`, folga do `dy` em `inverter_nao_pula_nem_da_tranco`.**
   - Antes, a folga era o `travel` de 220 px do "Deslizar", para todos os estilos.
   - Agora sai do quanto o `dy` do estilo anda na tela, medido na própria trajetória.
   - Conferido à mão com o `dy` zerado no `aim` [medido]: o teste antigo passava com a
     regressão no Suave, no Subir e no Descer, e o novo falha em cada um
     ("Smooth Fast true 1: dy -291.97 -> 0.92"; Subir e Descer ±443 px/s → ±1,09).
     Depois a regressão foi desfeita.
3. **`07359e1`, `CONFIG_VERSION + 1`** no lugar do literal `7` nos dois testes de
   restaurar. Conferido à mão com `CONFIG_VERSION = 7` e um `reset_keeping` que perde a
   `version` [medido]: os testes antigos passavam e os novos falham.

O movimento aprovado continua igual: as 1.382.400 poses do `17da099` e do `07359e1` deram
iguais, texto por texto [medido]. Suíte no `07359e1` [medido]: no Windows, fmt ok, test 203/203 em debug e release, e clippy
sem aviso (normal, `e2e` e `aarch64-apple-darwin`); no WSL, 143/143 em debug e release, mais clippy e
fmt. Revisor próprio dos três commits: ok. Ele conferiu que
todo `step` do app recebe `dt` > 0 (`frame_loop`: 0,001 a 0,1 s; `demo_gif`; o teste da
prévia) e que nenhum caminho perde o primeiro quadro. Deixou um risco latente: se o
`clamp` do `frame_loop` saísse e chegasse um `dt` 0 com o card fechado, o card ficaria
`Hidden`, o `update_flyout` zeraria o `flyout_open` e o clique de abrir se perderia.
**Resolvido no `015e1e3`** (abaixo).

### Rodada 2 dos revisores da sessão pai

Os 3 revisores aprovaram a 3a por consenso. Dois recomendaram dois ajustes baratos, e a
sessão pai mandou fazer os dois, cada um num commit:

1. **`015e1e3`, o pedido conta com `dt` inválido.**
   - No `1848671`, o card parado com `dt` inválido voltava sem mudar o estado. Isso
     deixava o risco acima e uma assimetria: em movimento, a inversão já valia.
   - Agora o `dt` inválido vale 0 nos dois casos. O `run` faz a transição (sai do repouso
     na pose de partida, invisível ou atrás da barra no "Deslizar"; o "Nenhuma" abre na
     hora) e volta antes de andar. Não depende mais do limite do `frame_loop` (comentário
     no `step`).
   - O `parado_desenha_direto` confere, nos dois repousos, que o card fica igual ao
     `CardMotion::at(open, 0.0)` (a mola recém-criada, sem andar), que o pedido contou e
     que outro `dt` inválido não o faz andar. Falhou com o código do `1848671`
     ("Smooth true com 0") [medido].
2. **`b87cc1f`, `CONFIG_VERSION + 1` nos testes de carga.**
   `version_maior_nunca_e_rebaixada`, o caso do `idle_widget` desconhecido (em
   `voltar_para_a_1_4_e_de_novo_para_a_2_0`) e
   `arquivo_com_erro_nao_e_regravado_pelo_padrao_de_login` geram o TOML com `format!`. O
   `version_in(…version = 7…)` testa só o leitor e ficou. Não há teste que falhe antes:
   o efeito só apareceria com o `CONFIG_VERSION` em 7.

No `b87cc1f` [medido]:
- poses: as 1.382.400 continuam iguais às do `17da099`, texto por texto;
- suíte no Windows: fmt ok, test 203/203 em debug e release, clippy sem aviso (normal, `e2e`
  e `aarch64-apple-darwin`);
- suíte no WSL: 143/143 em debug e release, mais clippy e fmt;
- `graphify update .`: 5.966 nós, 13.525 arestas.

Revisor próprio do `015e1e3`: ok. Ele deixou uma ressalva teórica, de gravidade baixa,
que fica só registrada:
- um `dt` inválido tira o card do repouso para `Moving` sem andar. No passo seguinte o
  card já está em `Moving`, e o limite de 1/60 s do primeiro passo não vale.
  Exemplo: `step(true, 0.0)` e depois `step(true, 0.25)` começam a animação 0,25 s
  adiantada.
- é o mesmo comportamento de antes do `1848671` (com `dt` 0 o `min` já dava 0) e não
  muda pose aprovada;
- no app não acontece: o `frame_loop` manda 0,001 a 0,1 s, o `demo_gif` usa
  `slow / fps` e o teste da prévia tira os intervalos menores que 1e-6;
- dá para fechar com uma marca de "acabou de sair do repouso", se a sessão pai ou o dono
  quiserem.

**Só registrados, sem corrigir** (pedido da sessão pai):
- A cauda do "Estourar" desenha uns 3 quadros a mais a 60 Hz, ou uns 7 a 144 Hz, pela
  camada escalada a cada abertura [conta]. O `EPS_SCALE` é 5e-4 e o limite de
  `transforms()` é 1e-4. Faz parte do movimento aprovado.
- `timed_pose` e `demo_pose` refazem a bisseção do `CardMotion::time` (25 poses calculadas)
  por quadro: alguns µs, sem alocar.
- Um `Spring` com `x` e `target` enormes e de sinais opostos (perto de ±1e38) faz
  `x - target` dar infinito, e a mola vai ao alvo com um salto. O estado continua finito
  e a mola para.
- Os botões de restaurar não são testados eles mesmos: o teste cobre
  `Config::restore_defaults`, que os dois chamam.
- Achado meu: outros 3 testes do `config.rs` usavam o literal `7` como "versão mais
  nova" nos textos TOML. Corrigido depois, no `b87cc1f`.

**Medições** (`docs/medicoes/2.0-m3a.md`, corrigido):
- quais commits de código vieram depois da medição e por que o caminho por quadro não
  muda;
- o `4ba5693` dá um quadro a mais **só ao abrir**, e não "por abrir ou fechar": ao
  fechar, o card é escondido sem desenhar [lido];
- os limites do método: p50 e p95 misturam o quadro direto e o escalado, e com 2
  execuções e um A/A de até ~20% só uma regressão maior que isso seria vista;
- o card aberto e assentado não foi medido parado; pela leitura do código, ele não pede
  quadro [lido];
- como reproduzir: o gancho e o player mudo, escritos no doc.

### Revisão por workflow

`wf_4cd7d5e2-72c`, só leitura e sem testes: 4 revisores ((1) config e panics de dados
externos, (2) consumo por quadro e parado, (3) matemática da mola, interrupção e fim,
(4) regra de negócio, prévia, textos e telas) e até 3 verificadores por achado, que
tentavam refutar. 16 agentes.

| Revisor | Achado | Resultado |
|---|---|---|
| (1) config/panic | nenhum | — |
| (2) consumo | bisseção por quadro no `timed_pose` do "A seguir" | refutado 3 de 3: custo de µs, saída certa |
| (2) consumo | `demo_key` → `demo_len` faz 2 bisseções | refutado 2 de 3 |
| (3) mola | o quadro em que a mola assenta não é desenhado: fica na tela o último em movimento ("Estourar": escala ≈ 1,0003 pela camada escalada, opacidade 253/254) | **confirmado**, 0 de 3 refutaram |
| (4) negócio | o mesmo | **confirmado**, 0 de 3 refutaram |

- **Corrigido** no `4ba5693`: a `FlyoutSig` leva `anim` (abrindo ou fechando), que muda
  no quadro em que o card assenta.
- O `4ba5693` teve **revisor próprio**: ok, nada a corrigir.
- Os `17da099`, `d5e6179` e `7e65421` tiveram **revisor próprio**: ok, nada a corrigir. Ele
  conferiu que os botões fazem o mesmo de antes e que nenhum limite novo alcança os
  valores do app. O corte em ζ·ω·dt só difere do antigo na escala do "Estourar" ao abrir,
  com o que falta abaixo de 2e-9 contra o `eps` de 5e-4 [conta], e o resultado é o mesmo
  `snap`. O ramo do Mac do `restore_defaults` só se prova na CI do Mac.

### Bugs fora do escopo (registrados, não corrigidos)

- `preview_follows_every_visual_option` (captura, `--ignored`) falha **igual na base e
  no novo** em "Letras › Botão no card / Onde fica / Monitor". Já existia.
- (Revisor do `4ba5693`) A dica do card pode ficar na tela com 2 a 4% de opacidade: o
  `hint_on` não entra na `FlyoutSig`. Já existia.
- (Revisor do `4ba5693`) `vol_fill`/`mix_fill` também estão fora da assinatura; a
  diferença fica abaixo de um pixel. Já existia.
- O `card_launchers` não é determinístico (lê os apps instalados).
- (Sessão pai, dedução da leitura; risco baixo) `Shared::save_config`
  (`src/shared.rs`, perto das linhas 387 a 398) roda o `sanitize` na config da memória
  sem subir o `config_version`: quem copiou a config naquela versão fica com o valor
  antigo.
- (Sessão pai, dedução da leitura; risco baixo) `lyrics_bg::fill_rect` não limita `r` ao
  tamanho do canvas: um retângulo enorme que cruze o recorte alocaria `rows` e `dither`
  pela largura inteira. Hoje só o `fill` chama, com o tamanho do canvas.

### Não verificado

- **O `4ba5693` não passou pelas capturas nem pela medição** (rodaram no `d0d824a`). Ele
  só redesenha um quadro a mais ao abrir, o da pose parada [lido]. Passou pela suíte
  inteira e pelo revisor próprio, mas **não foi conferido pixel a pixel no app rodando**.
- O card aberto e assentado não foi medido parado (só o fechado).
- Ninguém olhou o app rodando com os olhos; as medições rodaram o app, mas só contaram
  quadros.
- 120 e 144 Hz só em teste (a máquina é de 60 Hz).
- As correções depois do `d0d824a` não passaram pelas capturas nem pela medição de
  custo: o despejo das poses mostra que o movimento não muda, e o caminho de desenho é
  o mesmo.
- **Capturas do Mac contra a base:** não comparadas. A CI do Mac rodou, mas ninguém
  baixou os artefatos dela para comparar com os da base.

### Decisões minhas além da letra do pedido

- Enviei primeiro o `4ba5693` ao `m3a` e o commit dos docs depois, para a ponta do push
  de código não ter `[skip ci]`. Não fez diferença: o push no `m3a` não dispara a CI,
  que só roda à mão (ver "CI no `m3a`").
- A identidade do git não está configurada nesta máquina; os commits usam
  `-c user.name/user.email` com o mesmo autor do histórico, sem gravar na config.
- A miniatura das configurações começa no cartão fechado do estilo, como a base (o
  plano não falava disso; sem isso a prévia do "Deslizar" mudava antes do clique).

### CI no `m3a`

No `m3a` a CI só roda à mão. Os workflows do Windows, do Linux e do macOS rodam por push
só em `main`, `linux` e `macos`, por pull request ou por `workflow_dispatch`; o push do
`m3a` não dispara nada [conferido pela API pública do GitHub]. Nesta sessão o `gh` não
estava autenticado. Depois do `gh auth login` do dono, a sessão pai disparou os três por
`workflow_dispatch` no `97235d9`. O código dele é o do `b87cc1f`: os commits depois são só
de docs.

**Resultado no `97235d9`** [conferido pela sessão pai com `gh run view`]:

| Sistema | Run | Resultado |
|---|---|---|
| Windows | 47831550126 | success (build) |
| Linux | 47831555470 | success: build, shots e `deny (bans licenses sources)` passaram; `deny (advisories)` falhou (job com `continue-on-error`) |
| macOS | 47831561682 | success (build); o job `release` foi pulado, como deve ser num branch |

**O `deny (advisories)`:** RUSTSEC-2026-0649 e RUSTSEC-2026-0650, no `serde_json`
1.0.154; a correção é a 1.0.157 ou mais nova.
- **Não atingem o Taskbeat** [lido pela sessão pai no fonte da crate]. O caminho do
  `$serde_json::private::RawValue` no `de.rs` (linhas 1726 e 2292) está atrás de
  `#[cfg(feature = "raw_value")]`. O projeto usa `serde_json = "1"` só com as features
  padrão e não usa `RawValue` em `src/`.
- **Fica para depois:** subir para `>= 1.0.157` (`cargo update -p serde_json`) num PR
  próprio de dependência, fora da 3a. Valeria também para a `hotfix/1.4.3`, pelo host da
  extensão que lê JSON do navegador; é decisão do dono.

Para rodar de novo:

```powershell
gh workflow run windows.yml --ref m3a; gh workflow run linux.yml --ref m3a; gh workflow run macos.yml --ref m3a
```

## Sessão 1: PR-40, 42, 41a e o protótipo (30/11/2026)

Escrita quando a sessão parou esperando o dono. O que ela diz do `Toggle` e do protótipo
foi resolvido na sessão 2.

- Branch `m3a` = `c463fc7` (de `4926885`), enviado. Só push do `m3a`.
- **Parado** no PR-41b, esperando a resposta do dono por estilo. O `Toggle` continua em uso; o protótipo não tem commit
  (`src/card_motion.rs` e trechos de `demo_gif.rs`/`main.rs`, só `cfg(test)`; cópia em `build/m3a-prototipo.patch`).

### Para o dono ver (no worktree m3a-impl-1bf11c, pasta ignorada pelo git, 159 MB)
`C:\Users\USUARIO\codes\Rust\taskbeat\.claude\worktrees\m3a-impl-1bf11c\build\m3a-movimento\index.html` (abre direto no navegador)
- 24 GIFs `<estilo>-<rapida|normal|lenta>.gif` (antes à esquerda, depois à direita; abrir, fechar, abrir e fechar no meio, fechar e
  reabrir no meio), 7 `-normal-camera-lenta.gif`, gráficos de deslocamento, escala e opacidade, e a tabela de tempos.
- Nomes: smooth = Suave, slide = Deslizar, rise = Subir, drop = Descer, pop = Estourar, zoom = Zoom, fade = Esmaecer, none = Nenhuma.

### Tempos da proposta (calculados pela mola, não cronometrados), × a duração de hoje
Abrir: Suave, Zoom e Esmaecer 1,01; Subir e Descer 1,08; Estourar 1,09; Deslizar 1,21. Fechar: 0,97 em todos, Deslizar 1,00. Limite 1,25.
(Iguais nas 3 velocidades. No "A seguir" o Suave abre em 1,02.)
O que muda de sensação, para o dono decidir:
- Abre saindo da velocidade zero; hoje o Suave e o Zoom arrancam. 95% do caminho em 0,6 × a duração.
- Ao fechar, hoje acelera até o fim; a mola parte rápido e amacia (menos o Deslizar, que cruza a borda em velocidade).
- **Interromper demora mais que hoje:** hoje a inversão refaz só o pedaço andado; a mola leva a resposta inteira. Na velocidade normal,
  reabrir com metade do fechar andada: Suave 50 → 233 ms, Deslizar 104 → 354 ms, Estourar 68 → 343 ms. Fechar com 40% do abrir andado:
  Suave 113 → 155 ms, Deslizar 139 → 222 ms, Estourar 191 → 174 ms. É o preço de não trocar a velocidade na hora; dá para encurtar.
- Estourar mantém o passar e voltar de hoje (mesma frequência e amortecimento da curva atual); passa de 1 em 3,9%, como hoje.

### Itens 2 a 4
| Item | Commit |
|---|---|
| Hash dourado do `fill`, com o código da base | da2cd5d |
| Defeito 1: gravar passa pelo sanitize | 3c4a889 |
| Defeito 2: restaurar padrões não rebaixa a version | 6b566aa |
| Defeito 3: arquivo ilegível não vira instalação nova | f26f361 |
| PR-40 config v6 | 9fc4cdd |
| PR-42 fundo recortável, BgCache por janela | 8269381 |
| PR-41a Spring | 183c804 |
| Plano e docs | 8efa7bb, c463fc7 |

Provas (código `183c804`; `c463fc7` é só docs):
- Os três testes dos defeitos falharam antes: gravou 9999/NaN/"roxo"; version 5 no lugar de 7; "religou".
- Suíte local: Windows 194/194 debug e release (base 176), WSL 135/135 debug e release (base 121); fmt; clippy com deny sem aviso no
  Windows, `--features e2e`, `aarch64-apple-darwin` e Linux.
- Compatibilidade executada: 200 configs v6 sorteadas abertas com `toml::from_str` pelo código da v1.4.2 e da `origin/hotfix/1.4.3`,
  compiladas numa cópia: as 104 chaves que elas conhecem ficaram iguais, e só as 7 novas são ignoradas. O app delas não foi aberto.
- Capturas Windows: base duas vezes, 126 arquivos e 11.152 hashes; 26 de 27 grupos iguais. O `shots_card_mixer` não é determinístico
  (usa o mixer vivo do PC: o som do dono), fica fora. Depois × base: os mesmos 26 iguais. O `zz_fuzz` deu diferente na 1ª vez por causa do
  arnês (um cache novo por quadro perdia a troca de música); com um cache persistente, como era o `thread_local`, igual. Linux 18/18 iguais.
- Custo (medianas, 9 rodadas): fundo da letra 2560x1440 5,46 → 5,38 ms (A/A 2,2%); card dentro do A/A depois de 30 rodadas (−2,3 a +1,3%,
  A/A até 4,9%); `present` −4,2 (A/A 12,8%) e barras +4,8 (A/A 4,8%). Alocações do fundo no segundo quadro: 0 (teste).
- CI no `c463fc7`: Windows 46462948280 verde, Linux 46462963007 verde. macOS 46462956341 **não rodou** (o GitHub não conseguiu runner,
  cancelado); novo disparo 46466059231 verde, com o job `release` pulado. Capturas do Mac ainda não comparadas com a base (ficam para o código final). Nenhum job publica de um branch (`release` só com tag ou release).

### Decisões minhas além da letra do plano
- `unread` no `Config` (fora do arquivo): com o arquivo ilegível nada grava até uma carga que dê certo, e não só naquela abertura.
- `Config::path()` em `cfg(test)` nunca é a pasta da pessoa.
- A miniatura da tela cheia das configurações também tem o seu `BgCache` (o plano falava das janelas da letra).
- Repouso da mola por energia (distância e velocidade juntas, menor que ε): mais estrito que a regra do plano e não volta a se mexer.

### Onde o plano não bateu
- "Nada muda em `padroes_do_mac_sao_os_de_antes`": o teste comparava a `version = 5`; ela sai da comparação, os padrões continuam.
- As fixtures v0 a v4 são reconstruídas: o repositório público começa na v5.

### Não verificado
- O app em execução (Taskbeat do dono aberto). GIF é 50 fps. Revisão por workflow: depois da troca.
