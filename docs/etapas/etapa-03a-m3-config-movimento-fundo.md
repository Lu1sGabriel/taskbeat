# Etapa 3a: config v6, movimento e fundo animado (M3, PR-40 a PR-42)

**Estado:** plano aceito pelo dono em 30/11/2026. Executado: PR-40, 42 e 41a em 30/11;
PR-41b em 06 e 07/12/2026, com os 8 estilos aprovados pelo dono olhando os GIFs
(06/12). **O resultado espera o aceite do dono.** Relatório:
`docs/etapas/relatorios/etapa-03a-relatorio.md`.

**Base:** `origin/m2c` = `4926885` (depois do `965fb8d`, só docs). A 2c ainda não foi aceita (espera o soak da
base `1004ef8`), então a `release/2.0` fica em `1004ef8` e o trabalho vai para o
branch novo `m3a`, a partir do `m2c`. Se o `m2c` ganhar uma correção, ela entra
por merge. A `release/2.0` só avança depois dos dois aceites, na ordem.

**Fontes:** `docs/plano-implementacao-2.0.md` (PR-40 a 45, 52, 53, 60),
`docs/plano-proximas-versoes.md` (F1 a F5) e três consultas de leitura ao código
de `a615432` e à documentação, em 30/11/2026. O que foi conferido no código pela
sessão pai está marcado com **[lido]**; o resto vem das consultas e **a
implementação pode refutá-lo**. **[conta]** é cálculo, sem medição.

## Decisões do M3 (rodada de perguntas)

| Pergunta | Resposta |
|---|---|
| Escopo | **Enxuto:** as páginas (PR-43 e 44) vão para o começo do M6; a imagem girada vai ao PR-64; o `Mip` já existe (`Image::mip`, `render.rs:207` [lido]) |
| Movimento | **Refazer:** mola em cada canal da pose, nos 8 estilos, na prévia e no GIF |
| Campo de texto (PR-45) | **Os três sistemas** |
| Apps vistos | **Arquivo separado** (`sources.toml`), só com o dia, gravado a partir do M4 |

O M3 fica em duas etapas, uma sessão de cada vez:
- **3a (este plano):** PR-40, 41 e 42.
- **3b:** PR-45 (núcleo, Windows, Mac, Wayland e X11), com plano próprio e
  protótipos antes. Estimativa da consulta: 2.400 a 3.600 linhas, com
  `libxkbcommon` nova no Linux.

## O que o plano geral tinha de errado

- **O card do Windows recebe foco e teclado** [lido]: `Class::Flyout` usa
  `WINDOW_EX_STYLE(0)` e o `flyout_proc` já trata o `Esc` (`overlay/window.rs`). O
  risco do plano vale só para a ilha do Mac e a do Linux.
- **A mola dentro do `Toggle` não serve** [lido]: `v` é tempo normalizado e cada
  estilo aplica a curva dele por cima. A mola ali suavizaria duas vezes.
- **`serde(alias)` no `always_show_widget` não serve:** um bool não vira
  `IdleWidget`, e toda config v5 cairia na carga tolerante.
- **Falta o `idle_after_min`** (decisão D-1) na lista de campos.
- **`seen_sources` e `pinned` saem do `config.toml` da v6:** o primeiro vira
  arquivo próprio (PR-53), o segundo nasce no PR-72, só com default.

## Ordem

1. PR-40 (config v6).
2. PR-42 reduzido (`fill_rect`, `BgCache`).
3. PR-41a (`Spring`).
4. PR-41b (o movimento), **protótipo primeiro**. Parada para o dono ver.
5. Suíte, revisão por workflow, correções, suíte de novo, push só do `m3a`, CI.

## O que cada item faz

### PR-40 `feat(config): config v6`

**Campos novos:** `idle_widget` (`Full`, `Compact`, `Hidden`), `idle_after_min`
(padrão 5; 0 = só sem sessão), `art_click`, `motion`, `cover_viz`, `sources`
(`SourceFilter { mode, ids }`) e `onboarding_done`. `CONFIG_VERSION = 6`. Nenhuma
opção nova aparece nas telas nesta etapa.

**`always_show_widget` continua existindo, como espelho:**
- é gravado sempre (`idle_widget != Hidden`), sincronizado num `set_idle()` e no
  `sanitize`;
- `idle_widget` migra **por ausência da chave**, e não por número de versão: sem
  ela, `true` vira `Full` e `false` vira `Hidden`. Com as duas, vale `idle_widget`;
- assim quem volta para a 1.4.x e depois para a 2.0 não perde a escolha, e a 1.4.3
  não mostra o widget a quem o escondeu.

**Instalação nova:** `idle_widget = Compact` e `onboarding_done = false`.
- "Nova" é só `ErrorKind::NotFound` do arquivo e do legado. Hoje **qualquer** erro
  de leitura vira "nada salvo" [lido]: um arquivo travado ou sem permissão viraria
  instalação nova e seria gravado por cima.
- Quem já tem arquivo (inclusive com erro de sintaxe) recebe `Full` e
  `onboarding_done = true`.
- `Compact` **age como `Full`** até o PR-52 (`idle_visible() = != Hidden`). O
  interruptor das telas continua: desligar vira `Hidden`; ligar vira `Full`, sem
  mexer se já for `Compact`.

**Três defeitos que já existem e entram aqui, em commits próprios, com teste que
falha antes:**
- `update_config` grava sem `sanitize` [lido], contra o `CLAUDE.md`;
- o "Restaurar padrões" faz `..Config::default()` [lido] e **rebaixa a `version`**
  de um arquivo mais novo. Passa a `Config::reset_keeping(&self)`, que guarda a
  `version`, `onboarding_done` e `login_default_applied` (Windows e Mac);
- o erro de leitura que não é `NotFound`, acima: avisa, usa os padrões em memória e
  **não grava**.

**Limites:** `sources.ids` até 200, cada um até 256 bytes; aparar, tirar controles e
repetidos, descartar o longo (nunca fatiar). Um item ruim não derruba a lista.
`SourceFilter` com `#[serde(default)]` próprio. Tabelas depois de `version`.

**`sources.toml`:** só o formato, descrito em `docs/historico/config.md` (id, nome e
**dia** em que tocou; até 50; `write_atomic`; botão Limpar no M4). O código nasce no
PR-53, com quem usa.

**Testes:** fixtures v0 a v5 (`always_show_widget` `true`, `false` e ausente); v6
ida e volta; v6 regravada sem as chaves novas, como a 1.4.3 faria; nova, sem
permissão, ilegível e com erro de sintaxe; `version = 7` mantida; reset; limites.
Os testes que usam 6 como "futuro" passam a 7. Nada muda em
`padroes_do_mac_sao_os_de_antes`.

**Risco que fica:** na 1.4.2 uma config v6 desta etapa abre [lido pela consulta], mas
os enums do M5 em campos antigos fariam a 1.4.2 voltar tudo aos padrões. Só lançar
a 1.4.3 antes reduz isso.

### PR-42 `perf(render): fundo da letra recortável`

- `lyrics_bg::fill_rect(cv, r, radius, art, t, mix, &mut BgCache)`, com
  `art: Option<&Image>` (sem capa continua o degradê). `fill` de tela inteira passa
  a ser `fill_rect` com raio 0 e **mantém o caminho de hoje**.
- O `thread_local` único sai: cada janela tem o seu `BgCache`, com buffers
  reaproveitados.
- O retângulo com canto ou recorte é um ramo à parte; nunca escreve fora do clip.
- Continua só no Windows e no Mac (o Linux entra no PR-63).
- **Prova:** hash dourado do `fill` **gravado antes** de mexer (3 tamanhos, 3 `mix`,
  com e sem capa, troca de música); dois caches intercalados não se misturam; zero
  alocação no segundo quadro; custo antes e depois, com A/A.

### PR-41a `feat(anim): mola`

`Spring { x, v, target, omega, zeta }`, com integração exata:
- `zeta = 1`: com y0 = x − T e c = v0 + ω·y0, `x' = T + (y0 + c·dt)·e^(−ω·dt)` e
  `v' = (v0 − ω·c·dt)·e^(−ω·dt)`;
- `zeta < 1`: a forma fechada subamortecida, só para o "Estourar", que hoje passa
  cerca de 3% do tamanho e volta;
- ω = 4,744 / resposta, que dá 95% na resposta, saindo do repouso [conta].
- **Repouso:** |x − T| < ε e |v| < ε·ω; aí `x = T`, `v = 0` e devolve `false`. O ε é
  por canal (px, escala, opacidade).
- **Números:** `dt` não finito ou ≤ 0 não anda; ω·dt > 40 ou resposta ≤ 0 vai direto
  ao alvo; nada de NaN.
- **Testes:** um passo de a+b igual a dois; 95% na resposta; sem passar do alvo
  **saindo do repouso** com `zeta = 1`; velocidade contínua no retarget; `dt` em
  {0, −1, 5, 1e9, NaN, inf}.

### PR-41b `feat(animacao): movimento por molas nos estilos do card`

**O que muda:** no lugar do `Toggle`, um `CardMotion` com uma mola por canal (`dy`,
`scale`, `alpha`); o brilho e o anel do "Estourar" seguem um relógio disparado ao
abrir. Uma interrupção só muda o alvo e **mantém a velocidade**.

- **Uma fonte só:** saindo do repouso, a forma fechada dá a pose em qualquer `t`.
  A prévia das configurações, o "A seguir", o GIF e o card usam a mesma função.
- **Duração percebida:** o `response` sai da duração de hoje, por estilo e por
  velocidade. Proposta inicial [conta]: resposta = 0,6 × duração, que chega a 99,9%
  em 1,17 × a duração. **Limite:** do clique até o repouso (aberto) ou até sumir
  (fechado), no máximo 1,25 × a duração de hoje. Medir, por estilo.
- **Fechar** termina quando o card sumiu de verdade: opacidade ≤ 0,004, ou no
  `Slide` quando passou da borda da barra. O alvo do `Slide` fica além da borda, para
  ele cruzar com velocidade em vez de arrastar a cauda.
- **Inverter no meio:** Subir e Descer voltam para o lado de onde vinham enquanto
  não assentaram. Nada pula de posição, escala, opacidade ou velocidade.
- **`CardAnim::None`** continua seco. O primeiro passo saindo do repouso continua
  limitado a 1/60 s.
- **Custo:** `draw_posed` e as camadas não mudam. O quadro caro é o que tem
  transformação; sem ela (escala = 1 e sem brilho), o card desenha direto, como hoje.
- O `mixer_anim`, o hover e a ilha **não** entram (PR-60); o vsync de 120/144 Hz
  também não.

**Protótipo e parada.** Antes de tirar o `Toggle`, a sessão gera, para os 8 estilos
e 3 velocidades, GIFs lado a lado (antes e depois), com abrir, fechar e **interromper
no meio**, mais um gráfico de `dy`, escala e opacidade por tempo. Ela **para e manda
os arquivos**: o dono vê e aprova, ajusta ou recusa, por estilo. Estilo recusado fica
como é hoje só se o dono disser.

**Testes:** os de hoje, adaptados (`comeca_e_termina_no_lugar`, `curvas_continuas`,
`sentidos`, `estourar_passa_e_volta`); repouso dentro do limite; inverter em 20
pontos sem salto de posição **nem de velocidade**; 60, 120 e 144 Hz chegam à mesma
pose no mesmo instante; prévia = card quadro a quadro. O
`padrao_igual_ao_de_antes` sai, e o commit diz por quê.

## Pronto (definição desta etapa)

- [ ] **Suíte inteira verde, uma por vez:** `cargo fmt --all --check`; testes em debug
      e release no Windows; clippy sem aviso no Windows (também `--features e2e`) e no
      `aarch64-apple-darwin`; WSL em debug e release, e clippy; CI dos três no `m3a`
      (a suíte local está verde; **a CI não rodou**: no `m3a` ela só roda por
      `workflow_dispatch`, que pede o `gh` autenticado; ver o relatório).
- [x] Capturas determinísticas (método da 2c): iguais às da base em tudo, menos nos
      quadros **do meio** das animações. O card parado não muda um pixel.
- [x] Custo do quadro e p95 ao abrir e fechar, antes e depois, com A/A; alocações
      não sobem; CPU parado não sobe (o app parado não tem quadro de animação).
- [x] **Compatibilidade:** uma config v6 gravada aqui abre na 1.4.2 e na 1.4.3 sem
      perder o que elas conhecem (lendo o código dessas versões e com fixture; sem
      abrir o app do dono).
- [x] **Docs:** `docs/historico/`, regras no `CLAUDE.md`, este plano e as linhas
      erradas dos dois planos gerais (foco do card, `Toggle`, alias, `Mip`, páginas no
      M6, `idle_after_min`, `sources.toml`).
- [ ] `graphify update .` (**não rodou:** o `graphify` não está instalado nesta máquina);
      [x] commits `tipo(área): …` com o `Co-Authored-By`; `docs` com
      `[skip ci]`.
- [x] **Revisão:** um `Workflow` com 4 revisores e até 3 verificadores por achado, só
      leitura e sem testes: (1) compatibilidade da config e panics de dados externos;
      (2) consumo por quadro e parado; (3) matemática da mola, interrupção e fim da
      animação; (4) regra de negócio, prévia igual ao card, textos e telas. Um commit
      de código depois da revisão recebe revisor próprio.
- [x] **Relatório:** o que mudou por item, provas com números, achados, o que não foi
      verificado, hashes e CI.

## Máquina e soak

Nesta noite roda o soak da base `1004ef8` (sessão da 2c). Enquanto ele durar, esta
sessão **não compila, não testa e não usa o WSL**: só lê e escreve. A sessão pai avisa
o começo e o fim. O Taskbeat do dono não é fechado nesta etapa.

## Fora do escopo

Páginas (M6), campo de texto (3b), imagem girada (PR-64), widget compacto (PR-52),
filtro de apps (PR-53), tutorial (PR-85), leitura do "reduzir movimento" do sistema e
taxa do monitor (PR-60), `2.0.0-beta.1`, 1.4.3, merge na `main`, PR, tag, release e
avanço da `release/2.0`.

## Riscos

| Risco | Proteção |
|---|---|
| O movimento novo parece pior | Protótipo e aprovação por estilo antes de trocar |
| Cauda da mola alonga a animação e os quadros caros | Limite de 1,25 × e medição |
| Migração muda o que a pessoa escolheu | Espelho, migração por ausência, fixtures |
| `Compact` antes de existir | Age como `Full` até o PR-52 |
| O cache do fundo muda pixel | Hash dourado gravado antes |
| `m2c` ainda pode mudar | Merge no `m3a`; avanço na ordem |

## Doc consultada

| Item | Fonte | Efeito |
|---|---|---|
| Estilos e ativação de janelas, `SetForegroundWindow` | Microsoft Learn (consulta) | Card não é `NOACTIVATE`; fica para a 3b |
| `serde(alias)`, `default` e campos desconhecidos | código e `config.rs` [lido] | Espelho em vez de alias |
| Mola criticamente amortecida | dedução da forma fechada [conta] | ω = 4,744 / resposta; repouso por canal |
| Curvas e fases atuais | `anim.rs` inteiro [lido] | `CardMotion` no lugar do `Toggle` |
| Fundo da letra | `lyrics_bg.rs` e medições da 2a (consulta) | `fill_rect` mantém o caminho de tela inteira |
